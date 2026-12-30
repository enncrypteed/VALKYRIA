//! Keep the existing render iteration order and index removals by chunk.
use valkyria_core::{BlockPos, ChunkPos};
use valkyria_world::{FastHashMap, FastHashSet};
use std::collections::HashSet;

#[derive(Default)]
pub(crate) struct EndPortals {
    all: HashSet<BlockPos>,
    by_chunk: FastHashMap<ChunkPos, FastHashSet<BlockPos>>,
}

impl EndPortals {
    pub(crate) fn insert(&mut self, pos: BlockPos) -> bool {
        if !self.all.insert(pos) {
            return false;
        }
        self.by_chunk
            .entry(pos.chunk_pos())
            .or_default()
            .insert(pos);
        true
    }

    pub(crate) fn remove(&mut self, pos: &BlockPos) -> bool {
        if !self.all.remove(pos) {
            return false;
        }
        let chunk = pos.chunk_pos();
        if let Some(bucket) = self.by_chunk.get_mut(&chunk) {
            bucket.remove(pos);
            if bucket.is_empty() {
                self.by_chunk.remove(&chunk);
            }
        }
        true
    }

    pub(crate) fn remove_chunk(&mut self, chunk: ChunkPos) -> bool {
        let Some(bucket) = self.by_chunk.remove(&chunk) else {
            return false;
        };
        for pos in bucket {
            self.all.remove(&pos);
        }
        true
    }

    pub(crate) fn clear(&mut self) {
        self.all.clear();
        self.by_chunk.clear();
    }
}

impl std::ops::Deref for EndPortals {
    type Target = HashSet<BlockPos>;

    fn deref(&self) -> &Self::Target {
        &self.all
    }
}

impl<'a> IntoIterator for &'a EndPortals {
    type Item = &'a BlockPos;
    type IntoIter = std::collections::hash_set::Iter<'a, BlockPos>;

    fn into_iter(self) -> Self::IntoIter {
        self.all.iter()
    }
}

#[test]
fn portal_reload_matches_flat_set_across_negative_boundaries() {
    let mut store = EndPortals::default();
    let mut expected = HashSet::new();
    for x in -18..=17 {
        for z in -2..=2 {
            let pos = BlockPos::new(x, 65, z);
            assert_eq!(store.insert(pos), expected.insert(pos));
            assert!(!store.insert(pos));
        }
    }
    for x in -19..=19 {
        let pos = BlockPos::new(x, 65, 1);
        assert_eq!(store.remove(&pos), expected.remove(&pos));
    }
    for cx in -2..=1 {
        let cp = ChunkPos::new(cx, -1);
        assert!(store.remove_chunk(cp));
        expected.retain(|pos| pos.chunk_pos() != cp);
        assert_eq!(&*store, &expected);
        assert!(!store.remove_chunk(cp));
    }
    store.clear();
    assert!(store.is_empty() && store.by_chunk.is_empty());
}
