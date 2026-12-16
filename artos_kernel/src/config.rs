use crate::math_engine::{Crit, MemGuard, RtTask};
use std::fs;
use std::path::Path;

pub struct MissionConfig {
    pub horizon_ms: f64,
    pub memguard: MemGuard,
    pub tasks: Vec<RtTask>,
    pub heavy_cycle: usize,
    pub heavy_passes: u64,
}

pub fn write_default_config(path: &Path, cores: usize) -> Result<(), String> {
    let content = format!(
"horizon_ms=200.0\nmg_cores={}\nmg_budget=150.0\nmg_period_ms=1.0\nmg_lat_ms=0.00012\nheavy_cycle=4\nheavy_passes=64\ntask=1|CBF_Actuator|HI|90|{}|10.0|10.0|1.2|1.6|0.1|40.0\ntask=2|AI_Perception|HI|75|{}|20.0|20.0|4.5|12.0|0.2|450.0\ntask=3|LLM_Planner|LO|30|0|25.0|25.0|6.0|6.0|0.0|800.0\n",
        cores.min(4), cores.saturating_sub(1), cores.saturating_sub(2)
    );
    fs::write(path, content).map_err(|e| e.to_string())
}

pub fn load_mission_config(path: &Path, cores: usize) -> Result<MissionConfig, String> {
    if !path.exists() {
        write_default_config(path, cores)?;
    }
    let raw = fs::read_to_string(path).map_err(|e| e.to_string())?;
    let mut cfg = MissionConfig {
        horizon_ms: 200.0,
        memguard: MemGuard {
            cores: cores.min(4),
            budget: 150.0,
            period_ms: 1.0,
            lat_ms: 0.00012,
        },
        tasks: Vec::new(),
        heavy_cycle: 4,
        heavy_passes: 64,
    };
    for line in raw
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
    {
        let (k, v) = line.split_once('=').ok_or("Bad syntax")?;
        match k.trim() {
            "horizon_ms" => cfg.horizon_ms = v.trim().parse().map_err(|_| "Bad horizon")?,
            "mg_cores" => cfg.memguard.cores = v.trim().parse().map_err(|_| "Bad mg_cores")?,
            "mg_budget" => cfg.memguard.budget = v.trim().parse().map_err(|_| "Bad mg_budget")?,
            "mg_period_ms" => {
                cfg.memguard.period_ms = v.trim().parse().map_err(|_| "Bad mg_period")?
            }
            "mg_lat_ms" => cfg.memguard.lat_ms = v.trim().parse().map_err(|_| "Bad mg_lat")?,
            "heavy_cycle" => cfg.heavy_cycle = v.trim().parse().map_err(|_| "Bad heavy_cycle")?,
            "heavy_passes" => {
                cfg.heavy_passes = v.trim().parse().map_err(|_| "Bad heavy_passes")?
            }
            "task" => {
                let p: Vec<&str> = v.split('|').map(str::trim).collect();
                if p.len() != 11 {
                    return Err("Task requires 11 fields".into());
                }
                let crit = match p[2] {
                    "HI" => Crit::High,
                    "LO" => Crit::Low,
                    _ => return Err("Crit must be HI or LO".into()),
                };
                cfg.tasks.push(RtTask {
                    id: p[0].parse().map_err(|_| "Bad id")?,
                    name: p[1].into(),
                    crit,
                    prio: p[3].parse().map_err(|_| "Bad prio")?,
                    core: p[4].parse().map_err(|_| "Bad core")?,
                    period: p[5].parse().map_err(|_| "Bad period")?,
                    deadline: p[6].parse().map_err(|_| "Bad deadline")?,
                    c_lo: p[7].parse().map_err(|_| "Bad c_lo")?,
                    c_hi: p[8].parse().map_err(|_| "Bad c_hi")?,
                    block: p[9].parse().map_err(|_| "Bad block")?,
                    misses: p[10].parse().map_err(|_| "Bad misses")?,
                });
            }
            _ => return Err(format!("Unknown key: {}", k)),
        }
    }
    if cfg.tasks.is_empty() {
        return Err("No tasks in config".into());
    }
    Ok(cfg)
}
