use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::Ordering::Relaxed;
use std::time::Duration;

use anyhow::{Result, bail};
use clap::{Parser, Subcommand};
use diskusage_core::history::{before_is_estimate, culprits};
use diskusage_core::{
    Baseline, Node, NodeKind, Progress, Store, cleanup, format_bytes, format_delta, format_time,
    home_dir, scan_and_save, schedule,
};

#[derive(Parser)]
#[command(
    name = "diskusage",
    about = "Scan disk usage and keep a history of snapshots"
)]
struct Cli {
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// Scan a folder (default: home) and save a snapshot.
    Scan {
        #[arg(long)]
        root: Option<PathBuf>,
        /// Recorded with the snapshot: manual, schedule, cli.
        #[arg(long, default_value = "cli")]
        trigger: String,
        /// Print nothing but errors (for launchd).
        #[arg(long)]
        quiet: bool,
    },
    /// List stored snapshots, newest first.
    List {
        #[arg(long, default_value_t = 20)]
        limit: usize,
    },
    /// Show which folders grew or shrank between the newest snapshot and an earlier one.
    Diff {
        /// prev | 24h | 7d | 30d
        #[arg(long, default_value = "prev")]
        since: String,
        #[arg(long, default_value_t = 15)]
        top: usize,
    },
    /// Manage the twice-daily scheduled scan (launchd agent).
    Schedule {
        #[command(subcommand)]
        action: ScheduleCmd,
    },
    /// Print the directory tree of a stored snapshot (default: newest).
    Show {
        id: Option<i64>,
        #[arg(long, default_value_t = 2)]
        depth: usize,
        #[arg(long, default_value_t = 10)]
        top: usize,
    },
    /// List cleanup suggestions from the newest snapshot of the home folder.
    Cleanup,
}

#[derive(Subcommand)]
enum ScheduleCmd {
    /// Install (or update) the launchd agent that runs `diskusage scan`.
    Install {
        /// Hours of day, comma separated.
        #[arg(long, value_delimiter = ',', default_values_t = schedule::DEFAULT_HOURS)]
        hours: Vec<u32>,
        #[arg(long)]
        root: Option<PathBuf>,
    },
    /// Remove the launchd agent.
    Remove,
    /// Show whether the schedule is installed and when it last ran.
    Status,
}

fn parse_baseline(s: &str) -> Result<Baseline> {
    Ok(match s {
        "prev" => Baseline::Previous,
        _ => {
            let (n, unit) = s.split_at(s.len().saturating_sub(1));
            let n: i64 = n
                .parse()
                .map_err(|_| anyhow::anyhow!("--since: dùng prev, 24h, 7d, 30d"))?;
            match unit {
                "h" => Baseline::HoursAgo(n),
                "d" => Baseline::HoursAgo(n * 24),
                _ => bail!("--since: dùng prev, 24h, 7d, 30d"),
            }
        }
    })
}

fn main() -> Result<()> {
    match Cli::parse().cmd {
        Cmd::Cleanup => {
            let home = home_dir();
            let store = Store::open_default()?;
            let Some(info) = store.latest(&home.to_string_lossy())? else {
                bail!("chưa có snapshot nào — chạy `diskusage scan` trước");
            };
            let tree = store.load_tree(&info)?;
            let report = cleanup::find(&tree, &home, &home);
            for safety in cleanup::Safety::ALL {
                let items: Vec<_> = report
                    .findings
                    .iter()
                    .filter(|f| f.category.safety == safety)
                    .collect();
                if items.is_empty() {
                    continue;
                }
                let total: u64 = items.iter().map(|f| f.size).sum();
                println!("\n{} — {}", safety.title(), format_bytes(total));
                for f in items {
                    println!(
                        "  {:>10}  ~/{}  ({})",
                        format_bytes(f.size),
                        f.rel_path,
                        f.category.title
                    );
                }
            }
            println!("\nCó thể dọn: {}", format_bytes(report.total()));
            if !report.protected.is_empty() {
                println!("\nĐược bảo vệ (dữ liệu trình duyệt, không bao giờ gợi ý xoá):");
                for (path, size) in &report.protected {
                    println!("  {:>10}  ~/{path}", format_bytes(*size));
                }
            }
        }
        Cmd::Scan {
            root,
            trigger,
            quiet,
        } => {
            let root = root.unwrap_or_else(home_dir);
            let progress = Arc::new(Progress::default());
            let ticker = (!quiet).then(|| {
                let p = progress.clone();
                std::thread::spawn(move || {
                    loop {
                        std::thread::sleep(Duration::from_millis(500));
                        if p.cancel.load(Relaxed) {
                            break;
                        }
                        eprint!(
                            "\r  {} tệp, {}…          ",
                            p.files.load(Relaxed),
                            format_bytes(p.bytes.load(Relaxed))
                        );
                    }
                })
            });
            let result = scan_and_save(&root, &trigger, &progress);
            progress.cancel.store(true, Relaxed); // stops ticker
            if let Some(t) = ticker {
                let _ = t.join();
                eprintln!();
            }
            let (info, tree) = result?;
            if !quiet {
                println!(
                    "Snapshot #{}: {} — {} tệp, {} giây",
                    info.id,
                    format_bytes(info.total_bytes),
                    info.file_count,
                    info.finished_at - info.started_at
                );
                if info.error_count > 0 {
                    println!(
                        "  {} mục không đọc được (cấp Full Disk Access cho terminal để đếm đủ)",
                        info.error_count
                    );
                }
                print_tree(&tree, 1, 15);
            }
        }
        Cmd::List { limit } => {
            let store = Store::open_default()?;
            for s in store.list(limit)? {
                println!(
                    "#{:<5} {}  {:>10}  {:>9} tệp  {:<8} {}",
                    s.id,
                    format_time(s.started_at),
                    format_bytes(s.total_bytes),
                    s.file_count,
                    s.trigger,
                    s.root
                );
            }
        }
        Cmd::Diff { since, top } => {
            let store = Store::open_default()?;
            let Some(latest) = store.list(1)?.into_iter().next() else {
                bail!("không có snapshot")
            };
            let Some(base) = store.baseline(&latest, parse_baseline(&since)?)? else {
                bail!("cần ít nhất 2 lần quét để so sánh")
            };
            println!(
                "#{} ({}) → #{} ({}): {} ({} → {})",
                base.id,
                format_time(base.started_at),
                latest.id,
                format_time(latest.started_at),
                format_delta(latest.total_bytes as i64 - base.total_bytes as i64),
                format_bytes(base.total_bytes),
                format_bytes(latest.total_bytes)
            );
            let deltas = store.diff(&base, &latest)?;
            for (title, growing) in [("Tăng nhiều nhất", true), ("Giảm nhiều nhất", false)]
            {
                let list = culprits(&deltas, growing, top);
                if list.is_empty() {
                    continue;
                }
                println!("\n{title}:");
                for d in list {
                    let before = match d.before {
                        Some(b) => format_bytes(b),
                        None if before_is_estimate(&d) => "<50 MB".into(),
                        None => "—".into(),
                    };
                    let after = d.after.map(format_bytes).unwrap_or_else(|| "<50 MB".into());
                    let path = if d.path.is_empty() {
                        "(toàn bộ)".to_string()
                    } else {
                        d.path.clone()
                    };
                    println!(
                        "  {:>11}  {before:>10} → {after:<10}  {path}",
                        format_delta(d.delta())
                    );
                }
            }
        }
        Cmd::Schedule { action } => match action {
            ScheduleCmd::Install { hours, root } => {
                let cli = std::env::current_exe()?;
                let root = root.unwrap_or_else(home_dir);
                schedule::install(&cli, &root, &hours)?;
                println!(
                    "Đã cài lịch quét lúc {:?} giờ: {}",
                    hours,
                    schedule::plist_path().display()
                );
            }
            ScheduleCmd::Remove => {
                schedule::uninstall()?;
                println!("Đã gỡ lịch quét");
            }
            ScheduleCmd::Status => {
                match schedule::installed_hours() {
                    Some(h) => println!(
                        "Đã cài: {:?} giờ, launchd {}",
                        h,
                        if schedule::is_loaded() {
                            "đang chạy"
                        } else {
                            "chưa nạp"
                        }
                    ),
                    None => println!("Chưa cài lịch quét"),
                }
                if let Some(s) = Store::open_default()?.last_scheduled()? {
                    println!(
                        "Lần quét theo lịch gần nhất: #{} lúc {}",
                        s.id,
                        format_time(s.started_at)
                    );
                }
                println!("Log: {}", schedule::log_path().display());
            }
        },
        Cmd::Show { id, depth, top } => {
            let store = Store::open_default()?;
            let info = match id {
                Some(id) => store.get(id)?,
                None => store.list(1)?.into_iter().next(),
            };
            let Some(info) = info else {
                bail!("không có snapshot")
            };
            println!("Snapshot #{} lúc {}", info.id, format_time(info.started_at));
            print_tree(&store.load_tree(&info)?, depth, top);
        }
    }
    Ok(())
}

fn print_tree(root: &Node, depth: usize, top: usize) {
    println!("{}  {}", format_bytes(root.size), root.name);
    fn walk(n: &Node, level: usize, max: usize, top: usize) {
        for c in n.children.iter().take(top) {
            let pct = if n.size > 0 {
                c.size as f64 * 100.0 / n.size as f64
            } else {
                0.0
            };
            println!(
                "{:indent$}{:>10} {:>5.1}%  {}",
                "",
                format_bytes(c.size),
                pct,
                c.name,
                indent = level * 2
            );
            if level < max && c.kind == NodeKind::Dir {
                walk(c, level + 1, max, top);
            }
        }
    }
    walk(root, 1, depth, top);
}
