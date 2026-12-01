//! Generic ordered multi-select state for egui lists and grids.

use std::collections::BTreeMap;

/// Ordered multi-select map keyed by `K`, tracking visible items per pass.
pub struct MultiSelect<K, V> {
    picked: BTreeMap<K, V>,
    visible: Vec<(K, V)>,
    all: bool,
}

impl<K, V> Default for MultiSelect<K, V> {
    fn default() -> Self {
        Self {
            picked: BTreeMap::new(),
            visible: Vec::new(),
            all: false,
        }
    }
}

impl<K: Ord + Clone, V: Clone> MultiSelect<K, V> {
    /// Starts a new layout pass before visible rows report themselves.
    pub fn begin(&mut self) {
        self.visible.clear();
        self.all = false;
    }

    /// Records a visible item during the current pass.
    pub fn see(&mut self, key: K, value: V) {
        self.visible.push((key, value));
    }

    /// Applies any pending select-all request at the end of the pass.
    pub fn finish(&mut self) {
        if self.all {
            for (k, v) in &self.visible {
                self.picked.insert(k.clone(), v.clone());
            }
        }
    }

    /// Marks visible items in the current pass to select on [`Self::finish`].
    pub fn select_all_visible(&mut self) {
        self.all = true;
    }

    pub fn contains(&self, key: &K) -> bool {
        self.picked.contains_key(key)
    }

    pub fn active(&self) -> bool {
        !self.picked.is_empty()
    }

    pub fn len(&self) -> usize {
        self.picked.len()
    }

    pub fn is_empty(&self) -> bool {
        self.picked.is_empty()
    }

    pub fn toggle(&mut self, key: K, value: V) {
        if self.picked.remove(&key).is_none() {
            self.picked.insert(key, value);
        }
    }

    /// Clears all selected items; returns `true` when any item was cleared.
    pub fn clear(&mut self) -> bool {
        if self.picked.is_empty() {
            return false;
        }
        self.picked.clear();
        true
    }

    pub fn keys(&self) -> Vec<K> {
        self.picked.keys().cloned().collect()
    }

    pub fn values(&self) -> Vec<V> {
        self.picked.values().cloned().collect()
    }
}

#[cfg(test)]
mod tests {
    use super::MultiSelect;

    #[test]
    fn toggle_finish_and_clear_manage_visible_picks() {
        let mut s = MultiSelect::<u32, &'static str>::default();
        assert!(s.is_empty());
        s.begin();
        s.see(2, "beta");
        s.see(1, "alpha");
        s.toggle(2, "beta");
        assert!(s.contains(&2));
        assert_eq!(s.len(), 1);
        s.select_all_visible();
        s.finish();
        assert_eq!(s.keys(), vec![1, 2]);
        assert_eq!(s.values(), vec!["alpha", "beta"]);
        s.begin();
        s.see(3, "gamma");
        s.finish();
        assert_eq!(s.len(), 2);
        s.toggle(1, "alpha");
        assert_eq!(s.keys(), vec![2]);
        assert!(s.clear());
        assert!(!s.active());
        assert!(!s.clear());
    }
}
