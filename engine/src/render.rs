use crate::advise::Advised;
use crate::clean::{Cleaned, Refusal};
use crate::text::join;
use crate::types::{Item, Kind, Plan, Size, Verdict};
use crate::util::{gib, idle_days, now, tilde};
use std::fmt::Write;

fn title(kind: Kind) -> &'static str {
    match kind {
        Kind::Cache => "Caches",
        Kind::Model => "Downloaded models",
        Kind::Worktree => "Git worktrees",
        Kind::Simulator => "iOS simulators",
        Kind::Runtime => "Simulator runtimes",
        Kind::Emulator => "Android emulators",
    }
}

pub fn size_text(size: Size) -> String {
    match size.min {
        None => format!("up to {}", gib(size.max)),
        // Under 10% apart is the same number to a reader.
        Some(min) if ((size.max - min) as f64) < size.max as f64 * 0.1 || min == size.max => gib(size.max),
        Some(min) => format!("{} to {}", gib(min), gib(size.max)),
    }
}

pub fn total<'a>(items: impl Iterator<Item = &'a Item>) -> Size {
    items.fold(Size { min: Some(0), max: 0 }, |sum, i| Size { min: Some(sum.min.unwrap_or(0) + i.size.min.unwrap_or(0)), max: sum.max + i.size.max })
}

fn last_used(item: &Item) -> String {
    match (&item.last_activity, idle_days(item.last_activity.as_ref().map(|a| a.at.as_str()), now())) {
        (Some(a), Some(0)) => format!("last activity today ({})", a.source),
        (Some(a), Some(days)) => format!("last activity {days}d ago ({})", a.source),
        _ => "no activity found".into(),
    }
}

pub fn plan(plan: &Plan) -> String {
    let mut out = format!("{}: {} free of {}   plan {}\n\n", plan.host, gib(plan.free), gib(plan.total), plan.id);
    for (heading, verdict) in [("READY TO DELETE", Verdict::Ready), ("NEEDS A LOOK", Verdict::Check), ("IN USE, NOT OFFERED", Verdict::Blocked)] {
        let group: Vec<&Item> = plan.items.iter().filter(|i| i.verdict == verdict).collect();
        if group.is_empty() {
            continue;
        }
        let _ = writeln!(out, "{heading}");
        for kind in Kind::ALL {
            let own: Vec<&Item> = group.iter().copied().filter(|i| i.kind == kind).collect();
            if own.is_empty() {
                continue;
            }
            let _ = writeln!(out, "  {}: {}, {}", title(kind), own.len(), size_text(total(own.iter().copied())));
            for i in own {
                let _ = writeln!(out, "    {}  {:<14} {}", i.id, size_text(i.size), i.name);
                if verdict != Verdict::Blocked {
                    let _ = writeln!(out, "        {}; {}", i.what, last_used(i));
                }
                if verdict != Verdict::Ready {
                    let _ = writeln!(out, "        {}", join(&i.reasons));
                }
            }
        }
        out.push('\n');
    }
    if !plan.warnings.is_empty() {
        let _ = writeln!(out, "NOT CHECKED\n  {}", plan.warnings.join("\n  "));
    }
    out
}

pub fn item(item: &Item) -> String {
    let mut out = format!("{}  [{}]", item.name, serde_json::json!(item.verdict).as_str().unwrap_or(""));
    let mut row = |label: &str, value: &str| {
        let _ = write!(out, "\n{label:<14}{value}");
    };
    row("What", &item.what.to_string());
    if let Some(path) = &item.path {
        row("Where", &tilde(path));
    }
    row("Frees", &size_text(item.size));
    row("Activity", &last_used(item));
    let once = |i: usize, label: &'static str| if i == 0 { label } else { "" };
    item.reasons.iter().enumerate().for_each(|(i, r)| row(once(i, "Look at"), &r.to_string()));
    row("To restore", &item.recovery.to_string());
    item.loses.iter().take(12).enumerate().for_each(|(i, l)| row(once(i, "Lost for good"), l));
    if item.loses.len() > 12 {
        row("", &format!("and {} more", item.loses.len() - 12));
    }
    for (i, h) in item.history.iter().take(8).enumerate() {
        let day = h.at.as_deref().and_then(|a| a.get(..10)).unwrap_or("-");
        let state = if h.live { " (running)" } else if h.open { " (open)" } else { "" };
        row(once(i, "History"), &format!("{day}  {}: {}{state}  {}", h.source, h.title, tilde(&h.reference)));
    }
    out
}

pub fn advised(plan: &Plan, result: &Advised) -> String {
    let mut out = format!("Opinions of {}, not checked facts\n", result.model);
    for item in &plan.items {
        if let Some(o) = result.opinions.get(&item.id) {
            let advice = serde_json::json!(o.advice);
            let _ = write!(out, "\n{:<7} {}  {}\n        {}\n        {}\n", advice.as_str().unwrap_or(""), item.id, item.name, o.what, o.why);
        }
    }
    if let Some(problem) = &result.problem {
        let _ = write!(out, "\n{problem}");
    }
    out
}

pub fn cleaned(result: &Cleaned) -> String {
    let mut out = String::new();
    for o in &result.outcomes {
        let _ = writeln!(out, "{:<8} {}  {}\n         {}", o.status, o.id, o.name, Refusal { why: o.detail.clone(), reasons: o.reasons.clone() });
        if let Some(backup) = &o.backup {
            let _ = writeln!(out, "         backup: {}", tilde(backup));
        }
    }
    let _ = write!(out, "\nFree space: {} -> {}", gib(result.before), gib(result.after));
    out
}
