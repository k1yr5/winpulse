//! Subtree aggregation: sum CPU and memory across a process and its descendants.

use std::collections::HashMap;

use crate::tree::ProcessTree;

/// Aggregated totals for a node and everything beneath it.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct SubtreeTotals {
    pub cpu_percent: f32,
    pub memory_bytes: u64,
    pub process_count: usize,
}

#[inline]
fn clean_cpu(value: f32) -> f32 {
    if value.is_finite() && value > 0.0 {
        value
    } else {
        0.0
    }
}

/// Recursively computes totals for `pid`, inserting each visited node's totals
/// into `out`. Because the tree is acyclic and every node has at most one
/// parent, each node is visited exactly once when called on roots.
fn accumulate(
    tree: &ProcessTree,
    pid: u32,
    out: &mut HashMap<u32, SubtreeTotals>,
) -> Option<SubtreeTotals> {
    let node = tree.node(pid)?;
    let mut totals = SubtreeTotals {
        cpu_percent: clean_cpu(node.process.cpu_percent),
        memory_bytes: node.process.memory_bytes,
        process_count: 1,
    };
    for &child in &node.children {
        if let Some(child_totals) = accumulate(tree, child, out) {
            totals.cpu_percent += child_totals.cpu_percent;
            totals.memory_bytes = totals
                .memory_bytes
                .saturating_add(child_totals.memory_bytes);
            totals.process_count += child_totals.process_count;
        }
    }
    out.insert(pid, totals);
    Some(totals)
}

/// Total CPU, memory and process count for `pid` plus all of its descendants.
/// Returns `None` if `pid` is not in the tree.
pub fn subtree_totals(tree: &ProcessTree, pid: u32) -> Option<SubtreeTotals> {
    let mut scratch = HashMap::new();
    accumulate(tree, pid, &mut scratch)
}

/// Computes subtree totals for every node in the forest.
pub fn all_subtree_totals(tree: &ProcessTree) -> HashMap<u32, SubtreeTotals> {
    let mut out = HashMap::with_capacity(tree.len());
    for &root in tree.roots() {
        accumulate(tree, root, &mut out);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::ProcessInfo;

    fn fixture() -> ProcessTree {
        // 1 -> 2 -> 4
        // 1 -> 3
        // 9 (separate root)
        ProcessTree::build(&[
            ProcessInfo::new(1, None, "root")
                .with_cpu(1.0)
                .with_memory(100),
            ProcessInfo::new(2, Some(1), "mid")
                .with_cpu(2.5)
                .with_memory(200),
            ProcessInfo::new(3, Some(1), "leaf-a")
                .with_cpu(4.0)
                .with_memory(300),
            ProcessInfo::new(4, Some(2), "leaf-b")
                .with_cpu(0.5)
                .with_memory(50),
            ProcessInfo::new(9, None, "other-root")
                .with_cpu(7.0)
                .with_memory(700),
        ])
    }

    #[test]
    fn subtree_sums_self_and_descendants() {
        let tree = fixture();
        let root = subtree_totals(&tree, 1).unwrap();
        assert!((root.cpu_percent - 8.0).abs() < 1e-5);
        assert_eq!(root.memory_bytes, 650);
        assert_eq!(root.process_count, 4);

        let mid = subtree_totals(&tree, 2).unwrap();
        assert!((mid.cpu_percent - 3.0).abs() < 1e-5);
        assert_eq!(mid.memory_bytes, 250);
        assert_eq!(mid.process_count, 2);

        let leaf = subtree_totals(&tree, 4).unwrap();
        assert_eq!(leaf.cpu_percent, 0.5);
        assert_eq!(leaf.memory_bytes, 50);
        assert_eq!(leaf.process_count, 1);
    }

    #[test]
    fn separate_roots_do_not_leak_across_trees() {
        let tree = fixture();
        let other = subtree_totals(&tree, 9).unwrap();
        assert_eq!(other.cpu_percent, 7.0);
        assert_eq!(other.memory_bytes, 700);
        assert_eq!(other.process_count, 1);
    }

    #[test]
    fn unknown_pid_returns_none() {
        let tree = fixture();
        assert_eq!(subtree_totals(&tree, 12345), None);
    }

    #[test]
    fn all_subtree_totals_covers_every_node() {
        let tree = fixture();
        let totals = all_subtree_totals(&tree);
        assert_eq!(totals.len(), tree.len());
        assert_eq!(totals[&1].process_count, 4);
        assert_eq!(totals[&2].memory_bytes, 250);
        assert_eq!(totals[&9].process_count, 1);
        for pid in [1, 2, 3, 4, 9] {
            let direct = subtree_totals(&tree, pid).unwrap();
            assert_eq!(totals[&pid], direct);
        }
    }

    #[test]
    fn memory_saturates_and_bad_cpu_is_ignored() {
        let tree = ProcessTree::build(&[
            ProcessInfo::new(1, None, "a")
                .with_memory(u64::MAX)
                .with_cpu(f32::NAN),
            ProcessInfo::new(2, Some(1), "b")
                .with_memory(10)
                .with_cpu(-5.0),
            ProcessInfo::new(3, Some(1), "c")
                .with_memory(1)
                .with_cpu(2.0),
        ]);
        let total = subtree_totals(&tree, 1).unwrap();
        assert_eq!(total.memory_bytes, u64::MAX);
        assert_eq!(total.cpu_percent, 2.0);
        assert_eq!(total.process_count, 3);
    }
}
