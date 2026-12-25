//! Process tree construction and flattened tree views.
//!
//! Real process tables are messy: parents exit, PIDs get reused, and a corrupt
//! or racy snapshot can contain parent cycles. [`ProcessTree::build`] tolerates
//! all three:
//!
//! * a process whose parent PID is not in the table becomes a root (the forest
//!   equivalent of re-parenting an orphan to the top level);
//! * a link is ignored when both start times are known and the alleged parent
//!   started after its child (the parent PID was reused);
//! * parent cycles are broken by making the lowest-PID member of the cycle a
//!   root. The result is always a forest.

use std::collections::{HashMap, HashSet};

use crate::filter::matches_filter_for_display_with_ignored;
use crate::model::ProcessInfo;
use crate::sort::{compare_processes, SortKey};

/// One node in the resolved forest.
#[derive(Debug, Clone, PartialEq)]
pub struct TreeNode {
    pub process: ProcessInfo,
    /// Effective parent after orphan/reuse/cycle resolution.
    pub parent: Option<u32>,
    /// Direct children, sorted by PID ascending.
    pub children: Vec<u32>,
    pub depth: usize,
}

/// A row produced by flattening the tree for rendering.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FlatNode {
    pub pid: u32,
    pub depth: usize,
    /// Box-drawing prefix such as `"├─ "`, `"│  └─ "`. Empty for roots.
    pub prefix: String,
    /// True when at least one child row is visible beneath this node.
    pub has_children: bool,
}

/// An immutable process forest built from a process table.
#[derive(Debug, Clone)]
pub struct ProcessTree {
    nodes: Vec<TreeNode>,
    index: HashMap<u32, usize>,
    roots: Vec<u32>,
}

impl ProcessTree {
    /// Builds a forest from `processes`, tolerating orphaned, duplicated,
    /// reparented and cyclic parent links. Input order does not matter:
    /// duplicate PIDs keep the first occurrence and nodes are indexed by PID.
    pub fn build(processes: &[ProcessInfo]) -> Self {
        // 1. Deduplicate (first occurrence wins) and sort by PID for determinism.
        let mut seen = HashSet::new();
        let mut unique: Vec<ProcessInfo> = Vec::new();
        for proc_info in processes {
            if seen.insert(proc_info.pid) {
                unique.push(proc_info.clone());
            }
        }
        unique.sort_by_key(|p| p.pid);
        let count = unique.len();

        let index: HashMap<u32, usize> =
            unique.iter().enumerate().map(|(i, p)| (p.pid, i)).collect();

        // 2. Resolve candidate parent links, rejecting self-links, missing
        //    parents and implausible (PID-reuse) links.
        let mut parent_idx: Vec<Option<usize>> = vec![None; count];
        for (i, child) in unique.iter().enumerate() {
            let Some(ppid) = child.ppid else { continue };
            if ppid == child.pid {
                continue;
            }
            let Some(&pi) = index.get(&ppid) else {
                continue;
            };
            let parent = &unique[pi];
            let pid_was_reused = parent.start_time > 0
                && child.start_time > 0
                && parent.start_time > child.start_time;
            if !pid_was_reused {
                parent_idx[i] = Some(pi);
            }
        }

        // 3. Break parent cycles. Each node has at most one parent, so walking
        //    parent links either terminates or enters a single cycle. Cut the
        //    cycle at its lowest PID, which becomes the root of that component.
        let mut state = vec![0u8; count]; // 0 = unvisited, 1 = on current walk, 2 = done
        for start in 0..count {
            if state[start] != 0 {
                continue;
            }
            let mut path: Vec<usize> = Vec::new();
            let mut current = Some(start);
            while let Some(i) = current {
                match state[i] {
                    0 => {
                        state[i] = 1;
                        path.push(i);
                        current = parent_idx[i];
                    }
                    1 => {
                        if let Some(pos) = path.iter().position(|&x| x == i) {
                            let cycle = &path[pos..];
                            let lowest_pid_node = *cycle
                                .iter()
                                .min_by_key(|&&idx| unique[idx].pid)
                                .expect("cycle is non-empty");
                            parent_idx[lowest_pid_node] = None;
                        }
                        break;
                    }
                    _ => break,
                }
            }
            for i in path {
                state[i] = 2;
            }
        }

        // 4. Build child lists and roots. Because nodes are sorted by PID,
        //    iterating in order already yields sorted child PID lists.
        let mut children: Vec<Vec<u32>> = vec![Vec::new(); count];
        let mut roots: Vec<u32> = Vec::new();
        for (i, proc_info) in unique.iter().enumerate() {
            match parent_idx[i] {
                Some(pi) => children[pi].push(proc_info.pid),
                None => roots.push(proc_info.pid),
            }
        }
        for kids in children.iter_mut() {
            kids.sort_unstable();
        }
        roots.sort_unstable();

        // 5. Compute depths from the roots. Every node is reachable because all
        //    cycles were cut and every parent index points into the table.
        let mut depths = vec![0usize; count];
        let mut stack: Vec<usize> = roots.iter().map(|pid| index[pid]).collect();
        while let Some(i) = stack.pop() {
            for &child_pid in &children[i] {
                let ci = index[&child_pid];
                depths[ci] = depths[i] + 1;
                stack.push(ci);
            }
        }

        let parent_pids: Vec<Option<u32>> = parent_idx
            .iter()
            .map(|pi| pi.map(|j| unique[j].pid))
            .collect();

        let nodes: Vec<TreeNode> = unique
            .into_iter()
            .enumerate()
            .map(|(i, process)| TreeNode {
                process,
                parent: parent_pids[i],
                children: std::mem::take(&mut children[i]),
                depth: depths[i],
            })
            .collect();

        Self {
            nodes,
            index,
            roots,
        }
    }

    pub fn len(&self) -> usize {
        self.nodes.len()
    }

    pub fn is_empty(&self) -> bool {
        self.nodes.is_empty()
    }

    /// Root PIDs, ascending.
    pub fn roots(&self) -> &[u32] {
        &self.roots
    }

    /// All nodes in ascending PID order.
    pub fn nodes(&self) -> &[TreeNode] {
        &self.nodes
    }

    pub fn node(&self, pid: u32) -> Option<&TreeNode> {
        self.index.get(&pid).map(|&i| &self.nodes[i])
    }

    /// Direct children of `pid`, ascending by PID.
    pub fn children(&self, pid: u32) -> &[u32] {
        self.node(pid).map(|n| n.children.as_slice()).unwrap_or(&[])
    }

    /// All descendants of `pid` in pre-order, excluding `pid` itself.
    /// Returns `None` when `pid` is not in the tree.
    pub fn descendants(&self, pid: u32) -> Option<Vec<u32>> {
        self.node(pid)?;
        let mut out = Vec::new();
        self.collect_preorder_children(pid, &mut out);
        Some(out)
    }

    fn collect_preorder_children(&self, pid: u32, out: &mut Vec<u32>) {
        let Some(node) = self.node(pid) else { return };
        for &child in &node.children {
            out.push(child);
            self.collect_preorder_children(child, out);
        }
    }

    /// The order in which to kill a process tree: all descendants first
    /// (children before their own children's parent, leaves first), the root
    /// last. Returns `None` when `pid` is not in the tree.
    pub fn kill_order(&self, pid: u32) -> Option<Vec<u32>> {
        self.node(pid)?;
        let mut out = Vec::new();
        self.collect_postorder(pid, &mut out);
        Some(out)
    }

    fn collect_postorder(&self, pid: u32, out: &mut Vec<u32>) {
        let Some(node) = self.node(pid) else { return };
        for &child in &node.children {
            self.collect_postorder(child, out);
        }
        out.push(pid);
    }

    /// Roots sorted for display with `sort`.
    pub fn sorted_roots(&self, sort: SortKey) -> Vec<u32> {
        let mut roots = self.roots.clone();
        roots.sort_by(|&a, &b| {
            let (Some(na), Some(nb)) = (self.node(a), self.node(b)) else {
                return a.cmp(&b);
            };
            compare_processes(sort, &na.process, &nb.process)
        });
        roots
    }

    /// Children of `pid` sorted for display with `sort`.
    pub fn sorted_children(&self, pid: u32, sort: SortKey) -> Vec<u32> {
        let mut kids = self.children(pid).to_vec();
        kids.sort_by(|&a, &b| {
            let (Some(na), Some(nb)) = (self.node(a), self.node(b)) else {
                return a.cmp(&b);
            };
            compare_processes(sort, &na.process, &nb.process)
        });
        kids
    }

    /// Flattens the whole forest in depth-first pre-order, ordering siblings
    /// (and roots) by `sort`.
    pub fn flatten_sorted(&self, sort: SortKey) -> Vec<FlatNode> {
        let mut out = Vec::with_capacity(self.nodes.len());
        for root in self.sorted_roots(sort) {
            self.visit(root, 0, "", "", sort, &mut out);
        }
        out
    }

    /// Like [`flatten_sorted`](Self::flatten_sorted), but keeps only processes
    /// matching `needle` and the ancestors needed to preserve hierarchy.
    /// Box-drawing prefixes are recomputed from the pruned tree so they never
    /// point at hidden rows. An empty needle returns every row.
    pub fn flatten_filtered(&self, sort: SortKey, needle: &str) -> Vec<FlatNode> {
        self.flatten_filtered_inner(sort, needle, None)
    }

    /// Display variant of [`flatten_filtered`](Self::flatten_filtered) that
    /// ignores the command line of `own_pid` and its ancestor chain when
    /// matching (see [`crate::filter::matches_filter_for_display_with_ignored`]).
    /// Wrapper shells such as `cmd /c "winpulse tree --filter x"` therefore do
    /// not match themselves, while their name, PID, user, status and executable
    /// path remain searchable.
    pub fn flatten_filtered_for_display(
        &self,
        sort: SortKey,
        needle: &str,
        own_pid: u32,
    ) -> Vec<FlatNode> {
        self.flatten_filtered_inner(sort, needle, Some(own_pid))
    }

    /// `own_pid` plus every ancestor reachable through the tree's effective
    /// parent links. Cycle-safe even if called on a hand-built structure.
    fn self_and_ancestor_pids(&self, own_pid: u32) -> HashSet<u32> {
        let mut ignored = HashSet::new();
        let mut current = Some(own_pid);
        while let Some(pid) = current {
            if !ignored.insert(pid) {
                break;
            }
            current = self.node(pid).and_then(|node| node.parent);
        }
        ignored
    }

    fn flatten_filtered_inner(
        &self,
        sort: SortKey,
        needle: &str,
        own_pid: Option<u32>,
    ) -> Vec<FlatNode> {
        if needle.trim().is_empty() {
            return self.flatten_sorted(sort);
        }
        let ignored = match own_pid {
            Some(own_pid) => self.self_and_ancestor_pids(own_pid),
            None => HashSet::new(),
        };
        let mut keep: HashSet<u32> = HashSet::new();
        for &root in &self.roots {
            self.mark_keep(root, needle, &ignored, &mut keep);
        }
        let mut out = Vec::new();
        for root in self.sorted_roots(sort) {
            if keep.contains(&root) {
                self.visit_kept(root, 0, "", "", sort, &keep, &mut out);
            }
        }
        out
    }

    /// Returns true if this node or any descendant matches, adding kept PIDs to `keep`.
    fn mark_keep(
        &self,
        pid: u32,
        needle: &str,
        ignored_cmdline_pids: &HashSet<u32>,
        keep: &mut HashSet<u32>,
    ) -> bool {
        let Some(node) = self.node(pid) else {
            return false;
        };
        let mut any_child = false;
        for &child in &node.children {
            if self.mark_keep(child, needle, ignored_cmdline_pids, keep) {
                any_child = true;
            }
        }
        let self_matches =
            matches_filter_for_display_with_ignored(&node.process, needle, ignored_cmdline_pids);
        let matched = self_matches || any_child;
        if matched {
            keep.insert(pid);
        }
        matched
    }

    fn visit(
        &self,
        pid: u32,
        depth: usize,
        prefix: &str,
        child_base: &str,
        sort: SortKey,
        out: &mut Vec<FlatNode>,
    ) {
        let Some(node) = self.node(pid) else { return };
        out.push(FlatNode {
            pid,
            depth,
            prefix: prefix.to_string(),
            has_children: !node.children.is_empty(),
        });
        let kids = self.sorted_children(pid, sort);
        let total = kids.len();
        for (i, child) in kids.into_iter().enumerate() {
            let last = i + 1 == total;
            let next_prefix = format!("{child_base}{}", if last { "└─ " } else { "├─ " });
            let next_base = format!("{child_base}{}", if last { "   " } else { "│  " });
            self.visit(child, depth + 1, &next_prefix, &next_base, sort, out);
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn visit_kept(
        &self,
        pid: u32,
        depth: usize,
        prefix: &str,
        child_base: &str,
        sort: SortKey,
        keep: &HashSet<u32>,
        out: &mut Vec<FlatNode>,
    ) {
        if self.node(pid).is_none() {
            return;
        }
        let kids: Vec<u32> = self
            .sorted_children(pid, sort)
            .into_iter()
            .filter(|child| keep.contains(child))
            .collect();
        out.push(FlatNode {
            pid,
            depth,
            prefix: prefix.to_string(),
            has_children: !kids.is_empty(),
        });
        let total = kids.len();
        for (i, child) in kids.into_iter().enumerate() {
            let last = i + 1 == total;
            let next_prefix = format!("{child_base}{}", if last { "└─ " } else { "├─ " });
            let next_base = format!("{child_base}{}", if last { "   " } else { "│  " });
            self.visit_kept(child, depth + 1, &next_prefix, &next_base, sort, keep, out);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn family() -> Vec<ProcessInfo> {
        vec![
            ProcessInfo::new(1, None, "init"),
            ProcessInfo::new(2, Some(1), "alpha"),
            ProcessInfo::new(3, Some(1), "beta"),
            ProcessInfo::new(4, Some(2), "alpha-child"),
            ProcessInfo::new(6, Some(3), "beta-child"),
        ]
    }

    fn pids(rows: &[FlatNode]) -> Vec<u32> {
        rows.iter().map(|r| r.pid).collect()
    }

    #[test]
    fn builds_links_depths_and_children() {
        let tree = ProcessTree::build(&family());
        assert_eq!(tree.len(), 5);
        assert_eq!(tree.roots(), &[1]);
        assert_eq!(tree.node(1).unwrap().parent, None);
        assert_eq!(tree.node(1).unwrap().children, vec![2, 3]);
        assert_eq!(tree.node(4).unwrap().parent, Some(2));
        assert_eq!(tree.node(4).unwrap().depth, 2);
        assert_eq!(tree.node(6).unwrap().depth, 2);
        assert_eq!(tree.node(99), None);
        assert!(!tree.node(4).unwrap().children.contains(&999));
    }

    #[test]
    fn missing_parent_becomes_orphan_root() {
        let procs = vec![
            ProcessInfo::new(10, Some(999), "orphan.exe"),
            ProcessInfo::new(11, Some(10), "orphan-child.exe"),
        ];
        let tree = ProcessTree::build(&procs);
        assert_eq!(tree.roots(), &[10]);
        assert_eq!(tree.node(10).unwrap().parent, None);
        assert_eq!(tree.node(11).unwrap().parent, Some(10));
        assert_eq!(tree.node(11).unwrap().depth, 1);
    }

    #[test]
    fn self_parent_is_treated_as_root() {
        let tree = ProcessTree::build(&[ProcessInfo::new(5, Some(5), "self.exe")]);
        assert_eq!(tree.roots(), &[5]);
        assert_eq!(tree.node(5).unwrap().parent, None);
    }

    #[test]
    fn two_node_cycle_is_broken_at_lowest_pid() {
        let procs = vec![
            ProcessInfo::new(20, Some(10), "b.exe"),
            ProcessInfo::new(10, Some(20), "a.exe"),
        ];
        let tree = ProcessTree::build(&procs);
        assert_eq!(tree.roots(), &[10]);
        assert_eq!(tree.node(10).unwrap().parent, None);
        assert_eq!(tree.node(20).unwrap().parent, Some(10));
        assert_eq!(tree.node(20).unwrap().depth, 1);
        assert_eq!(tree.kill_order(10).unwrap(), vec![20, 10]);
    }

    #[test]
    fn three_node_cycle_with_tail_stays_a_forest() {
        // 30 -> 20 -> 10 -> 30 is a cycle; 40 hangs off 30.
        let procs = vec![
            ProcessInfo::new(10, Some(30), "a"),
            ProcessInfo::new(20, Some(10), "b"),
            ProcessInfo::new(30, Some(20), "c"),
            ProcessInfo::new(40, Some(30), "d"),
        ];
        let tree = ProcessTree::build(&procs);
        assert_eq!(tree.roots(), &[10]);
        assert_eq!(tree.len(), 4);
        assert_eq!(tree.node(10).unwrap().children, vec![20]);
        assert_eq!(tree.node(20).unwrap().children, vec![30]);
        assert_eq!(tree.node(30).unwrap().children, vec![40]);
        assert_eq!(tree.node(40).unwrap().depth, 3);
        let flattened = tree.flatten_sorted(SortKey::Pid);
        assert_eq!(pids(&flattened), vec![10, 20, 30, 40]);
        let mut visited = tree.descendants(10).unwrap();
        visited.push(10);
        visited.sort_unstable();
        assert_eq!(visited, vec![10, 20, 30, 40]);
    }

    #[test]
    fn cycle_with_attached_orphans_keeps_attached_trees() {
        let procs = vec![
            ProcessInfo::new(100, Some(200), "a"),
            ProcessInfo::new(200, Some(100), "b"),
            ProcessInfo::new(7, None, "separate-root"),
            ProcessInfo::new(8, Some(7), "child"),
        ];
        let tree = ProcessTree::build(&procs);
        assert_eq!(tree.roots(), &[7, 100]);
        assert_eq!(tree.node(8).unwrap().parent, Some(7));
    }

    #[test]
    fn pid_reuse_guard_ignores_parent_started_after_child() {
        let procs = vec![
            ProcessInfo::new(7, None, "new-parent").with_start_time(500),
            ProcessInfo::new(8, Some(7), "old-child").with_start_time(100),
        ];
        let tree = ProcessTree::build(&procs);
        assert_eq!(tree.roots(), &[7, 8]);
        assert_eq!(tree.node(8).unwrap().parent, None);
    }

    #[test]
    fn plausible_start_times_still_link() {
        let procs = vec![
            ProcessInfo::new(7, None, "parent").with_start_time(50),
            ProcessInfo::new(8, Some(7), "child").with_start_time(100),
        ];
        let tree = ProcessTree::build(&procs);
        assert_eq!(tree.roots(), &[7]);
        assert_eq!(tree.node(8).unwrap().parent, Some(7));
    }

    #[test]
    fn duplicate_pid_keeps_first_and_ignores_input_order() {
        let mut procs = family();
        procs.push(ProcessInfo::new(2, Some(1), "duplicate-ignored"));
        procs.reverse();
        let tree = ProcessTree::build(&procs);
        let node = tree.node(2).unwrap();
        // After reversing, the duplicate "duplicate-ignored" appears first and wins.
        assert_eq!(node.process.name, "duplicate-ignored");
        assert_eq!(tree.len(), 5);
        assert_eq!(tree.node(4).unwrap().parent, Some(2));
    }

    #[test]
    fn descendants_and_kill_order_put_descendants_first() {
        let tree = ProcessTree::build(&family());
        assert_eq!(tree.descendants(1).unwrap(), vec![2, 4, 3, 6]);
        assert_eq!(tree.descendants(2).unwrap(), vec![4]);
        assert_eq!(tree.descendants(4).unwrap(), Vec::<u32>::new());
        assert_eq!(tree.descendants(99), None);

        // Post-order: leaves before parents, root last.
        assert_eq!(tree.kill_order(1).unwrap(), vec![4, 2, 6, 3, 1]);
        assert_eq!(tree.kill_order(3).unwrap(), vec![6, 3]);
        assert_eq!(tree.kill_order(4).unwrap(), vec![4]);
        assert_eq!(tree.kill_order(99), None);
    }

    #[test]
    fn flatten_sorted_draws_box_prefixes() {
        let tree = ProcessTree::build(&family());
        let rows = tree.flatten_sorted(SortKey::Pid);
        assert_eq!(pids(&rows), vec![1, 2, 4, 3, 6]);
        let prefixes: Vec<&str> = rows.iter().map(|r| r.prefix.as_str()).collect();
        assert_eq!(prefixes, vec!["", "├─ ", "│  └─ ", "└─ ", "   └─ "]);
        assert_eq!(rows[0].depth, 0);
        assert_eq!(rows[2].depth, 2);
        assert!(rows[0].has_children);
        assert!(!rows[2].has_children);
    }

    #[test]
    fn flatten_sorted_orders_siblings_by_the_chosen_key() {
        let mut procs = family();
        procs[1].cpu_percent = 1.0; // alpha pid 2
        procs[2].cpu_percent = 50.0; // beta pid 3
        let tree = ProcessTree::build(&procs);
        let rows = tree.flatten_sorted(SortKey::Cpu);
        assert_eq!(pids(&rows), vec![1, 3, 6, 2, 4]);
        let rows = tree.flatten_sorted(SortKey::Name);
        assert_eq!(pids(&rows), vec![1, 2, 4, 3, 6]);
    }

    #[test]
    fn flatten_filtered_keeps_matches_and_ancestors() {
        let tree = ProcessTree::build(&family());

        let rows = tree.flatten_filtered(SortKey::Pid, "alpha-child");
        assert_eq!(pids(&rows), vec![1, 2, 4]);
        let prefixes: Vec<&str> = rows.iter().map(|r| r.prefix.as_str()).collect();
        assert_eq!(prefixes, vec!["", "└─ ", "   └─ "]);
        assert!(rows[0].has_children);
        assert!(rows[1].has_children);

        let rows = tree.flatten_filtered(SortKey::Pid, "beta");
        assert_eq!(pids(&rows), vec![1, 3, 6]);

        let rows = tree.flatten_filtered(SortKey::Pid, "nomatch-xyz");
        assert!(rows.is_empty());

        // An empty needle is identical to flatten_sorted.
        let all = tree.flatten_filtered(SortKey::Pid, "  ");
        assert_eq!(pids(&all), pids(&tree.flatten_sorted(SortKey::Pid)));
    }

    #[test]
    fn flatten_filtered_for_display_ignores_wrapper_ancestor_cmdlines() {
        let procs = vec![
            ProcessInfo::new(10, None, "opencode-pty.exe")
                .with_cmdline(["opencode-pty.exe", "host"]),
            ProcessInfo::new(20, Some(10), "powershell.exe").with_cmdline([
                "powershell.exe",
                "-Command",
                "winpulse tree --filter explorer",
            ]),
            ProcessInfo::new(30, Some(20), "cmd.exe").with_cmdline([
                "cmd.exe",
                "/c",
                "winpulse tree --filter explorer",
            ]),
            ProcessInfo::new(40, Some(30), "winpulse.exe").with_cmdline([
                "winpulse.exe",
                "tree",
                "--filter",
                "explorer",
            ]),
            ProcessInfo::new(50, None, "explorer.exe").with_cmdline(["explorer.exe"]),
            ProcessInfo::new(60, Some(30), "helper.exe").with_cmdline([
                "helper.exe",
                "--target",
                "explorer",
            ]),
        ];
        let tree = ProcessTree::build(&procs);

        // Wrapper ancestors (opencode-pty, powershell, cmd) and winpulse itself
        // do not self-match; real explorer.exe and helper.exe (sibling of
        // winpulse, so its argv stays searchable) do. Ancestors of matches are
        // kept for hierarchy.
        let rows = tree.flatten_filtered_for_display(SortKey::Pid, "explorer", 40);
        assert_eq!(pids(&rows), vec![10, 20, 30, 60, 50]);

        // A needle present only in the wrapper invocation matches nothing.
        let rows = tree.flatten_filtered_for_display(SortKey::Pid, "no-such-needle-xyz", 40);
        assert!(rows.is_empty());

        // Ancestor processes remain searchable by image name.
        let rows = tree.flatten_filtered_for_display(SortKey::Pid, "cmd.exe", 40);
        assert_eq!(pids(&rows), vec![10, 20, 30]);
    }

    #[test]
    fn empty_input_builds_empty_forest() {
        let tree = ProcessTree::build(&[]);
        assert!(tree.is_empty());
        assert_eq!(tree.len(), 0);
        assert!(tree.roots().is_empty());
        assert!(tree.flatten_sorted(SortKey::Pid).is_empty());
    }
}
