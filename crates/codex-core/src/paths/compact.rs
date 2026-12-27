//! How a graph's links and pieces lie in memory. A map has a million nodes
//! and more, and the player's world closes only a few of its ways: the graph
//! as that world leaves it shares everything with the graph as read, and
//! names only the nodes that differ.

use std::collections::HashMap;
use std::hash::{BuildHasherDefault, Hasher};
use std::ops::{Deref, DerefMut, Index};
use std::sync::Arc;

/// Shared until one side changes it, then copied.
#[derive(Clone, Debug, Default)]
pub(super) struct Shared<T>(Arc<T>);

impl<T> From<T> for Shared<T> {
    fn from(v: T) -> Self {
        Shared(Arc::new(v))
    }
}

impl<T> Deref for Shared<T> {
    type Target = T;
    fn deref(&self) -> &T {
        &self.0
    }
}

impl<T: Clone> DerefMut for Shared<T> {
    fn deref_mut(&mut self) -> &mut T {
        Arc::make_mut(&mut self.0)
    }
}

/// For maps by node or piece number that a search asks at every step: the
/// standard hash costs more there than the rest of the lookup.
#[derive(Clone, Copy, Default)]
struct ByNumber(u64);

impl Hasher for ByNumber {
    fn finish(&self) -> u64 {
        self.0
    }
    fn write(&mut self, bytes: &[u8]) {
        for &b in bytes {
            self.write_u32(u32::from(b));
        }
    }
    fn write_u32(&mut self, n: u32) {
        self.0 = (self.0.rotate_left(5) ^ u64::from(n)).wrapping_mul(0x9e37_79b9_7f4a_7c15);
        self.0 ^= self.0 >> 32;
    }
}

type Numbers<T> = HashMap<u32, T, BuildHasherDefault<ByNumber>>;

fn marked(mark: &[u64], node: u32) -> bool {
    mark.get(node as usize / 64)
        .is_some_and(|bits| bits >> (node % 64) & 1 == 1)
}

/// Nodes with other links than the graph as read, each with all it has left.
#[derive(Clone, Default)]
pub(super) struct Changed {
    /// Bit per node, so that the others cost no lookup.
    mark: Vec<u64>,
    /// Where a node's links lie in `to`.
    at: Numbers<[u32; 2]>,
    to: Vec<u32>,
}

impl Changed {
    pub(super) fn is_empty(&self) -> bool {
        self.at.is_empty()
    }

    pub(super) fn set(&mut self, node: u32, links: &[u32]) {
        let word = node as usize / 64;
        if self.mark.len() <= word {
            self.mark.resize(word + 1, 0);
        }
        self.mark[word] |= 1 << (node % 64);
        let from = self.to.len() as u32;
        self.to.extend_from_slice(links);
        self.at.insert(node, [from, self.to.len() as u32]);
    }

    fn get(&self, node: u32) -> Option<&[u32]> {
        if !marked(&self.mark, node) {
            return None;
        }
        let [from, end] = *self.at.get(&node)?;
        Some(&self.to[from as usize..end as usize])
    }
}

/// The nodes the links of one node lead to, in order.
#[derive(Clone)]
pub enum Edges<'a> {
    Whole(std::slice::Iter<'a, u32>),
    /// Steps from `node`, see [`FAR`].
    Short {
        node: u32,
        rest: &'a [i16],
    },
}

/// Not a step: the end follows as a whole number, low half first.
const FAR: i16 = i16::MIN;

impl Iterator for Edges<'_> {
    type Item = u32;

    #[inline]
    fn next(&mut self) -> Option<u32> {
        match self {
            Edges::Whole(to) => to.next().copied(),
            Edges::Short { node, rest } => {
                let (&step, tail) = rest.split_first()?;
                if step != FAR {
                    *rest = tail;
                    return Some(node.wrapping_add_signed(step.into()));
                }
                let (&[low, high], tail) = tail.split_first_chunk()?;
                *rest = tail;
                Some(u32::from(low as u16) | u32::from(high as u16) << 16)
            }
        }
    }
}

impl Edges<'_> {
    pub fn contains(&self, node: &u32) -> bool {
        self.clone().any(|n| n == *node)
    }

    pub fn is_empty(&self) -> bool {
        self.clone().next().is_none()
    }

    pub fn len(&self) -> usize {
        self.clone().count()
    }
}

impl std::fmt::Debug for Edges<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_list().entries(self.clone()).finish()
    }
}

impl PartialEq for Edges<'_> {
    fn eq(&self, other: &Self) -> bool {
        self.clone().eq(other.clone())
    }
}

impl<const N: usize> PartialEq<[u32; N]> for Edges<'_> {
    fn eq(&self, other: &[u32; N]) -> bool {
        self.clone().eq(other.iter().copied())
    }
}

impl<const N: usize> PartialEq<&[u32; N]> for Edges<'_> {
    fn eq(&self, other: &&[u32; N]) -> bool {
        self == *other
    }
}

/// The links of node `i`: `to[first[i]..first[i + 1]]`.
#[derive(Clone)]
struct Steps {
    first: Vec<u32>,
    to: To,
}

#[derive(Clone)]
enum To {
    Whole(Vec<u32>),
    Short(Vec<i16>),
}

impl Steps {
    #[inline]
    fn of(&self, node: u32) -> Edges<'_> {
        let i = node as usize;
        let links = self.first[i] as usize..self.first[i + 1] as usize;
        match &self.to {
            To::Whole(to) => Edges::Whole(to[links].iter()),
            To::Short(to) => Edges::Short {
                node,
                rest: &to[links],
            },
        }
    }

    /// The same links in half the room: nodes near each other have near
    /// numbers.
    fn short(&self) -> Steps {
        let nodes = 0..self.first.len() as u32 - 1;
        let step = |a: u32, b: u32| {
            i16::try_from(i64::from(b) - i64::from(a))
                .ok()
                .filter(|&s| s != FAR)
        };
        let room = nodes
            .clone()
            .flat_map(|a| self.of(a).map(move |b| step(a, b).map_or(3, |_| 1)))
            .sum();
        let mut to = Vec::with_capacity(room);
        let mut first = Vec::with_capacity(self.first.len());
        first.push(0);
        for a in nodes {
            for b in self.of(a) {
                match step(a, b) {
                    Some(s) => to.push(s),
                    None => to.extend([FAR, b as u16 as i16, (b >> 16) as u16 as i16]),
                }
            }
            first.push(to.len() as u32);
        }
        Steps {
            first,
            to: To::Short(to),
        }
    }
}

/// A graph's links.
#[derive(Clone)]
pub(super) struct Ways {
    all: Arc<Steps>,
    changed: Changed,
    count: usize,
}

impl Ways {
    pub(super) fn new(first: Vec<u32>, to: Vec<u32>) -> Ways {
        Ways {
            count: to.len(),
            all: Arc::new(Steps {
                first,
                to: To::Whole(to),
            }),
            changed: Changed::default(),
        }
    }

    pub(super) fn count(&self) -> usize {
        self.count
    }

    #[inline]
    pub(super) fn of(&self, node: u32) -> Edges<'_> {
        if !self.changed.is_empty()
            && let Some(links) = self.changed.get(node)
        {
            return Edges::Whole(links.iter());
        }
        self.all.of(node)
    }

    /// Room for `nodes` nodes: the new ones have no links yet.
    pub(super) fn grow(&mut self, nodes: usize) {
        let first = &mut Arc::make_mut(&mut self.all).first;
        let end = first.last().copied().unwrap_or_default();
        first.resize(nodes + 1, end);
    }

    /// Takes half the room from here on.
    pub(super) fn pack(&mut self) {
        if matches!(self.all.to, To::Whole(_)) {
            self.all = Arc::new(self.all.short());
        }
    }

    /// The same links but for the nodes in `new`.
    pub(super) fn with(&self, mut new: Changed) -> Ways {
        for &node in self.changed.at.keys() {
            if new.get(node).is_none() {
                new.set(node, self.changed.get(node).unwrap_or_default());
            }
        }
        let before: usize = new.at.keys().map(|&n| self.of(n).len()).sum();
        let count = self.count - before + new.to.len();
        new.to.shrink_to_fit();
        Ways {
            all: self.all.clone(),
            changed: new,
            count,
        }
    }
}

/// Which piece of the graph each node is in (links taken both ways): the
/// lowest node of the piece.
#[derive(Clone, Default)]
pub(super) struct Pieces {
    all: Arc<Vec<u32>>,
    /// Pieces under another number than in `all`.
    moved: Numbers<u32>,
    /// Nodes that are not where the rest of their piece went, and a bit
    /// for each.
    odd: Numbers<u32>,
    mark: Vec<u64>,
}

impl Pieces {
    pub(super) fn new(nodes: usize, ways: &Ways) -> Pieces {
        Pieces {
            all: Arc::new(Self::find(nodes, ways)),
            ..Default::default()
        }
    }

    fn find(nodes: usize, ways: &Ways) -> Vec<u32> {
        let mut parent: Vec<u32> = (0..nodes as u32).collect();
        fn root(p: &mut [u32], mut a: u32) -> u32 {
            while p[a as usize] != a {
                p[a as usize] = p[p[a as usize] as usize];
                a = p[a as usize];
            }
            a
        }
        for a in 0..nodes as u32 {
            for b in ways.of(a) {
                let (ra, rb) = (root(&mut parent, a), root(&mut parent, b));
                if ra != rb {
                    parent[ra.max(rb) as usize] = ra.min(rb);
                }
            }
        }
        // A root is the lowest of its piece, so this can be done in place.
        for a in 0..nodes as u32 {
            parent[a as usize] = root(&mut parent, a);
        }
        parent
    }

    /// The pieces with these links, told by what differs from `self`'s.
    /// Closing ways only splits pieces: most of each stays together.
    pub(super) fn with(&self, ways: &Ways) -> Pieces {
        let new = Self::find(self.all.len(), ways);
        // How much of a piece kept its number, and where the rest went.
        let mut parts: HashMap<u32, HashMap<u32, u32>> = HashMap::new();
        for (&old, &now) in self.all.iter().zip(&new) {
            if old != now {
                *parts.entry(old).or_default().entry(now).or_default() += 1;
            }
        }
        let mut kept: HashMap<u32, u32> = parts.keys().map(|&old| (old, 0)).collect();
        for (old, now) in self.all.iter().zip(&new) {
            if old == now
                && let Some(n) = kept.get_mut(old)
            {
                *n += 1;
            }
        }
        let moved: Numbers<u32> = parts
            .into_iter()
            .filter_map(|(old, to)| {
                let (now, n) = to.into_iter().max_by_key(|&(now, n)| (n, now))?;
                (n > kept[&old]).then_some((old, now))
            })
            .collect();
        let odd: Numbers<u32> = (0u32..)
            .zip(self.all.iter().zip(&new))
            .filter(|(_, (old, now))| moved.get(old).unwrap_or(old) != *now)
            .map(|(n, (_, &now))| (n, now))
            .collect();
        // A list of so many nodes would take more than the whole again.
        if odd.len() > new.len() / 8 {
            return Pieces {
                all: Arc::new(new),
                ..Default::default()
            };
        }
        let mut mark = vec![0; odd.keys().max().map_or(0, |&n| n as usize / 64 + 1)];
        for &n in odd.keys() {
            mark[n as usize / 64] |= 1 << (n % 64);
        }
        Pieces {
            all: self.all.clone(),
            moved,
            odd,
            mark,
        }
    }

    pub(super) fn iter(&self) -> impl Iterator<Item = u32> + '_ {
        (0..self.all.len()).map(|n| self[n])
    }
}

impl Index<usize> for Pieces {
    type Output = u32;

    #[inline]
    fn index(&self, node: usize) -> &u32 {
        if marked(&self.mark, node as u32)
            && let Some(piece) = self.odd.get(&(node as u32))
        {
            return piece;
        }
        let piece = &self.all[node];
        if self.moved.is_empty() {
            return piece;
        }
        self.moved.get(piece).unwrap_or(piece)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 0-1-2-3-4 both ways, 5 alone, 6-7.
    fn chain() -> Ways {
        let links: [&[u32]; 8] = [&[1], &[0, 2], &[1, 3], &[2, 4], &[3], &[], &[7], &[6]];
        let mut first = vec![0];
        let mut to = Vec::new();
        for l in links {
            to.extend(l);
            first.push(to.len() as u32);
        }
        Ways::new(first, to)
    }

    #[test]
    fn a_closed_way_changes_only_its_nodes() {
        let all = chain();
        let mut c = Changed::default();
        c.set(1, &[0]);
        c.set(2, &[3]);
        let some = all.with(c);
        assert!(Arc::ptr_eq(&all.all, &some.all));
        assert_eq!((all.count(), some.count()), (10, 8));
        assert_eq!([0, 1, 2].map(|n| some.of(n).next()), [1, 0, 3].map(Some));
        assert_eq!(some.of(1), [0]);
        assert_eq!(all.of(1), [0, 2]);
        // On top of that: what was changed before stays, or is replaced.
        let mut c = Changed::default();
        c.set(2, &[]);
        c.set(6, &[]);
        let less = some.with(c);
        assert_eq!(less.count(), 6);
        assert!(less.of(2).is_empty() && less.of(6).is_empty());
        assert_eq!(less.of(1), [0]);
        assert_eq!(less.of(7), [6]);
    }

    #[test]
    fn short_steps_lead_to_the_same_nodes() {
        let links: [(u32, &[u32]); 5] = [
            (0, &[1, 32_767, 32_768, 99_999]),
            (1, &[]),
            (32_768, &[0, 1, 32_769]),
            (65_535, &[65_534]),
            (99_999, &[0, 34_463, 67_232, 99_998]),
        ];
        let mut first = vec![0];
        let mut to = Vec::new();
        for n in 0..100_000 {
            to.extend(links.iter().filter(|l| l.0 == n).flat_map(|l| l.1));
            first.push(to.len() as u32);
        }
        let mut ways = Ways::new(first, to);
        ways.pack();
        assert!(matches!(ways.all.to, To::Short(_)));
        for (n, l) in links {
            assert!(ways.of(n).eq(l.iter().copied()), "{n}: {:?}", ways.of(n));
            assert_eq!(ways.of(n).len(), l.len());
        }
        assert!(ways.of(5).is_empty() && ways.of(0).contains(&32_768));
        ways.grow(100_001);
        assert!(ways.of(100_000).is_empty());
        assert_eq!(ways.of(65_535), &[65_534]);
        let mut c = Changed::default();
        c.set(0, &[99_999]);
        assert_eq!((ways.count(), ways.with(c).count()), (12, 9));
    }

    #[test]
    fn pieces_told_by_their_changes_are_the_pieces() {
        let all = chain();
        let whole = Pieces::new(8, &all);
        assert_eq!(whole.iter().collect::<Vec<_>>(), [0, 0, 0, 0, 0, 5, 6, 6]);
        // The larger part of a piece can lose its lowest node.
        for (cut, want) in [
            (vec![(0, vec![]), (1, vec![2])], [0, 1, 1, 1, 1, 5, 6, 6]),
            (vec![(3, vec![2]), (4, vec![])], [0, 0, 0, 0, 4, 5, 6, 6]),
            (vec![(6, vec![])], [0, 0, 0, 0, 0, 5, 6, 6]),
            (vec![(6, vec![]), (7, vec![])], [0, 0, 0, 0, 0, 5, 6, 7]),
        ] {
            let mut c = Changed::default();
            cut.iter().for_each(|(n, l)| c.set(*n, l));
            let ways = all.with(c);
            let split = whole.with(&ways);
            assert_eq!(split.iter().collect::<Vec<_>>(), want);
            assert_eq!(Pieces::new(8, &ways).iter().collect::<Vec<_>>(), want);
        }
    }
}
