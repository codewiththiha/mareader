//! Feature-neutral shortest-column packing for variable-height cards.

/// Assigns item indices to columns, always choosing the currently shortest one.
/// Heights are measured by the caller; `gap` is inserted between items in a column.
/// Ties go to the leftmost column, and item order is preserved within each column.
pub fn pack<T>(
    items: &[T],
    columns: usize,
    gap: f32,
    mut height: impl FnMut(&T) -> f32,
) -> Vec<Vec<usize>> {
    if columns == 0 {
        return Vec::new();
    }

    let mut packed = vec![Vec::new(); columns];
    let mut heights = vec![0.0_f32; columns];
    for (index, item) in items.iter().enumerate() {
        let column = heights
            .iter()
            .enumerate()
            .min_by(|(_, a), (_, b)| a.total_cmp(b))
            .map_or(0, |(column, _)| column);
        if !packed[column].is_empty() {
            heights[column] += gap;
        }
        packed[column].push(index);
        heights[column] += height(item).max(0.0);
    }
    packed
}

#[cfg(test)]
mod tests {
    use super::pack;

    #[test]
    fn assigns_each_item_to_the_shortest_column_and_preserves_order() {
        let heights = [5.0, 4.0, 3.0, 2.0, 1.0];
        assert_eq!(
            pack(&heights, 2, 1.0, |height| *height),
            [vec![0, 2, 3], vec![1, 4]]
        );
    }

    #[test]
    fn ties_choose_the_leftmost_column_and_empty_columns_remain() {
        let heights = [2.0, 2.0];
        assert_eq!(
            pack(&heights, 3, 0.0, |height| *height),
            [vec![0], vec![1], vec![]]
        );
    }

    #[test]
    fn zero_columns_returns_no_assignments() {
        assert!(pack(&[1], 0, 0.0, |_| 1.0).is_empty());
    }
}
