use crate::config::Config;
use crate::types::{Item, Plan, Verdict};
use crate::util::{Result, base, children, read_json, write_private};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::json;
use std::io::{BufRead, Write};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};

const KEEP_PLANS: usize = 30;

fn append(config: &Config, name: &str, record: &impl Serialize) -> Result<()> {
    let file = format!("{}/{name}", config.state);
    let fail = |e: std::io::Error| format!("{file}: {e}");
    std::fs::DirBuilder::new().recursive(true).mode(0o700).create(&config.state).map_err(fail)?;
    let mut line = serde_json::to_vec(record).map_err(|e| e.to_string())?;
    line.push(b'\n');
    let mut out = std::fs::OpenOptions::new().append(true).create(true).mode(0o600).open(&file).map_err(fail)?;
    out.write_all(&line).map_err(fail)
}

/// Reads one record at a time. A crash can leave a half-written last line, which is skipped.
fn each<T: DeserializeOwned>(config: &Config, name: &str, mut use_it: impl FnMut(T)) {
    let Ok(file) = std::fs::File::open(format!("{}/{name}", config.state)) else { return };
    for line in std::io::BufReader::new(file).split(b'\n').map_while(|l| l.ok()) {
        if let Ok(record) = serde_json::from_slice(&line) {
            use_it(record);
        }
    }
}

pub fn pretty(data: &impl Serialize) -> Result<Vec<u8>> {
    let mut out = Vec::new();
    let format = serde_json::ser::PrettyFormatter::with_indent(b" ");
    data.serialize(&mut serde_json::Serializer::with_formatter(&mut out, format)).map_err(|e| e.to_string())?;
    Ok(out)
}

pub fn save_plan(config: &Config, plan: &Plan) -> Result<()> {
    write_private(&format!("{}/plans/{}.json", config.state, plan.id), &pretty(plan)?)?;
    let files = plan_files(config);
    for old in &files[..files.len().saturating_sub(KEEP_PLANS)] {
        let _ = std::fs::remove_file(old);
    }
    Ok(())
}

/// The little that a menu bar needs, so it never has to read a whole plan.
pub fn save_summary(config: &Config, plan: &Plan) -> Result<()> {
    let of = |verdict: Verdict| {
        let items = plan.items.iter().filter(|i| i.verdict == verdict);
        json!({ "count": items.clone().count(), "bytes": items.map(|i| i.size.min.unwrap_or(0)).sum::<i64>() })
    };
    let data = json!({
        "plan": plan.id, "host": plan.host, "chip": plan.chip, "at": plan.created_at, "free": plan.free, "total": plan.total,
        "ready": of(Verdict::Ready), "check": of(Verdict::Check),
    });
    write_private(&format!("{}/summary.json", config.state), &pretty(&data)?)
}

fn plan_files(config: &Config) -> Vec<String> {
    children(&format!("{}/plans", config.state)).into_iter().filter(|f| f.ends_with(".json")).collect()
}

/// `latest` or a plan id.
pub fn load_plan(config: &Config, id: &str) -> Result<Plan> {
    let files = plan_files(config);
    let file = if id == "latest" {
        files.last().ok_or("nothing scanned yet: run `disk-manager scan`")?
    } else {
        files.iter().find(|f| base(f).trim_end_matches(".json") == id).ok_or_else(|| format!("no plan {id}"))?
    };
    read_json(file)
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct LogEntry {
    pub at: String,
    /// `start`, `deleted` or `failed`.
    pub event: String,
    pub plan: String,
    pub item: Item,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub freed: Option<i64>,
    #[serde(default)]
    pub backup: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

pub fn log(config: &Config, entry: &LogEntry) -> Result<()> {
    append(config, "log.jsonl", entry)
}

pub fn each_log(config: &Config, use_it: impl FnMut(LogEntry)) {
    each(config, "log.jsonl", use_it);
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Sample {
    pub at: String,
    pub free: i64,
}

pub fn save_sample(config: &Config, sample: &Sample) -> Result<()> {
    append(config, "free.jsonl", sample)
}

pub fn each_sample(config: &Config, use_it: impl FnMut(Sample)) {
    each(config, "free.jsonl", use_it);
}
