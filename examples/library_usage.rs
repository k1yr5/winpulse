//! Demonstrates the platform-independent winpulse data layer with offline fixtures.
//!
//! Run with:
//!
//! ```powershell
//! cargo run --example library_usage
//! ```

use winpulse::aggregate::subtree_totals;
use winpulse::format::format_bytes;
use winpulse::json::process_to_json;
use winpulse::model::ProcessInfo;
use winpulse::safety::critical_reason;
use winpulse::sort::SortKey;
use winpulse::sparkline::sparkline;
use winpulse::tree::ProcessTree;

fn main() {
    // A small synthetic process table: explorer -> terminal -> build tree, plus a critical PID.
    let processes = vec![
        ProcessInfo::new(1000, None, "explorer.exe")
            .with_cpu(1.5)
            .with_memory(120 * 1024 * 1024)
            .with_user("alice"),
        ProcessInfo::new(1100, Some(1000), "WindowsTerminal.exe")
            .with_cpu(2.0)
            .with_memory(150 * 1024 * 1024)
            .with_user("alice"),
        ProcessInfo::new(1200, Some(1100), "cargo.exe")
            .with_cpu(42.0)
            .with_memory(240 * 1024 * 1024)
            .with_user("alice")
            .with_cmdline(["cargo.exe", "build", "--release"]),
        ProcessInfo::new(1300, Some(1200), "rustc.exe")
            .with_cpu(63.5)
            .with_memory(480 * 1024 * 1024)
            .with_user("alice"),
        ProcessInfo::new(4, None, "System")
            .with_memory(144 * 1024)
            .with_user("SYSTEM"),
    ];

    let tree = ProcessTree::build(&processes);

    println!("== Process tree (CPU-sorted siblings) ==");
    for row in tree.flatten_sorted(SortKey::Cpu) {
        let node = tree.node(row.pid).expect("row exists in tree");
        println!(
            "{}{} ({})  cpu {:.1}%  mem {}",
            row.prefix,
            node.process.name,
            node.process.pid,
            node.process.cpu_percent,
            format_bytes(node.process.memory_bytes)
        );
    }

    let totals = subtree_totals(&tree, 1000).expect("root exists");
    println!(
        "\n== Subtree totals for explorer.exe (1000) ==\n{} processes, cpu {:.1}%, memory {}",
        totals.process_count,
        totals.cpu_percent,
        format_bytes(totals.memory_bytes)
    );

    let samples = [8.0, 14.0, 22.0, 51.0, 63.5, 44.0, 29.0, 18.0];
    println!(
        "\n== Sparkline (unicode blocks) ==\n{}",
        sparkline(&samples)
    );

    let cargo = tree.node(1200).expect("cargo.exe exists");
    println!(
        "\n== Process JSON (hand-rolled serializer) ==\n{}",
        process_to_json(&cargo.process).to_json()
    );

    println!("\n== Kill guard ==");
    for pid in [4, 1200] {
        let node = tree.node(pid).expect("pid exists");
        match critical_reason(pid, &node.process.name) {
            Some(reason) => println!("PID {pid} blocked: {reason}"),
            None => println!(
                "PID {pid} ({}) may be killed without --force",
                node.process.name
            ),
        }
    }
    if let Some(order) = tree.kill_order(1000) {
        println!("\nKill-tree order (descendants first): {order:?}");
    }
}
