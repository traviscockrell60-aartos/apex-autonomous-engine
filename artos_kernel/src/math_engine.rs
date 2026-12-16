pub fn tropical_convolve(a: &[f64], b: &[f64]) -> Vec<f64> {
    let n = a.len().min(b.len());
    (0..n)
        .map(|k| {
            (0..=k)
                .map(|j| a[j] + b[k - j])
                .fold(f64::INFINITY, f64::min)
        })
        .collect()
}

pub fn tropical_bounds(alpha: &[f64], beta: &[f64], dt: f64) -> (f64, f64) {
    let n = alpha.len().min(beta.len());
    let backlog = (0..n).map(|u| alpha[u] - beta[u]).fold(0.0f64, f64::max);
    let mut max_d = 0usize;
    for u in 0..n {
        if let Some(d) = (0..(n - u)).find(|&d| beta[u + d] >= alpha[u]) {
            max_d = max_d.max(d);
        }
    }
    (backlog, max_d as f64 * dt)
}

pub fn wasserstein_w1_miss_prob(samples: &[f64], eps: f64, d: f64) -> f64 {
    let n = samples.len() as f64;
    let mut lams = vec![0.0, 1e-4, 1.0, 10.0, 100.0];
    for &x in samples {
        if d > x + 1e-9 {
            lams.push(1.0 / (d - x));
        }
    }
    lams.into_iter()
        .map(|l| {
            let hinge: f64 = samples
                .iter()
                .map(|&x| (1.0 - l * (d - x).max(0.0)).max(0.0))
                .sum();
            l * eps + hinge / n
        })
        .fold(f64::INFINITY, f64::min)
        .clamp(0.0, 1.0)
}

pub fn freedman_tail(eta: f64, var_sq: f64, c_max: f64) -> f64 {
    (-(eta * eta) / (2.0 * (var_sq + c_max * eta / 3.0))).exp()
}

#[derive(Clone, Copy, Debug)]
pub struct MemGuard {
    pub cores: usize,
    pub budget: f64,
    pub period_ms: f64,
    pub lat_ms: f64,
}
impl MemGuard {
    pub fn delay(&self, win: f64, misses: f64) -> f64 {
        if self.cores <= 1 {
            return 0.0;
        }
        let rem = (self.cores - 1) as f64;
        (misses * rem * self.lat_ms)
            .min(rem * ((win / self.period_ms).ceil() + 1.0) * self.budget * self.lat_ms)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Crit {
    Low,
    High,
}

#[derive(Clone, Debug)]
pub struct RtTask {
    pub id: usize,
    pub name: String,
    pub crit: Crit,
    pub prio: i32,
    pub core: usize,
    pub period: f64,
    pub deadline: f64,
    pub c_lo: f64,
    pub c_hi: f64,
    pub block: f64,
    pub misses: f64,
}

pub fn verify_amc_max(
    tasks: &[RtTask],
    mg: &MemGuard,
) -> Result<Vec<(String, usize, f64, f64)>, String> {
    let mut out = Vec::new();
    for t in tasks {
        let sc: Vec<&RtTask> = tasks.iter().filter(|x| x.core == t.core).collect();
        let mut r_lo = t.c_lo + t.block;
        loop {
            let nxt = t.c_lo
                + t.block
                + mg.delay(r_lo, t.misses)
                + sc.iter()
                    .filter(|o| o.id != t.id && o.prio > t.prio)
                    .map(|o| (r_lo / o.period).ceil() * o.c_lo)
                    .sum::<f64>();
            if nxt > t.deadline {
                return Err(format!("LO fail on {}", t.name));
            }
            if (nxt - r_lo).abs() < 1e-6 {
                r_lo = nxt;
                break;
            }
            r_lo = nxt;
        }
        if t.crit == Crit::Low {
            out.push((t.name.clone(), t.core, r_lo, r_lo));
            continue;
        }
        let mut worst_hi = 0.0f64;
        let mut switches = vec![0.0];
        for lo in sc.iter().filter(|o| o.crit == Crit::Low && o.prio > t.prio) {
            let mut k = 0;
            while (k as f64) * lo.period < r_lo {
                switches.push((k as f64) * lo.period);
                k += 1;
            }
        }
        for s in switches {
            let mut r_hi = t.c_hi + t.block;
            loop {
                let nxt = t.c_hi
                    + t.block
                    + mg.delay(r_hi, t.misses)
                    + sc.iter()
                        .filter(|o| o.id != t.id && o.crit == Crit::High && o.prio > t.prio)
                        .map(|o| (r_hi / o.period).ceil() * o.c_hi)
                        .sum::<f64>()
                    + sc.iter()
                        .filter(|o| o.crit == Crit::Low && o.prio > t.prio)
                        .map(|o| ((s / o.period).floor() + 1.0) * o.c_lo)
                        .sum::<f64>();
                if nxt > t.deadline {
                    return Err(format!("HI fail on {}", t.name));
                }
                if (nxt - r_hi).abs() < 1e-6 {
                    r_hi = nxt;
                    break;
                }
                r_hi = nxt;
            }
            worst_hi = worst_hi.max(r_hi);
        }
        out.push((t.name.clone(), t.core, r_lo, worst_hi));
    }
    Ok(out)
}

pub fn cbf_filter(x: f64, u_nom: f64) -> (f64, f64, bool) {
    let h = 1.0 - x * x;
    let grad = -2.0 * x;
    let rhs = -4.0 * h + 0.15;
    if grad * u_nom >= rhs {
        (u_nom, h, false)
    } else if grad.abs() > 1e-6 {
        (u_nom.min(rhs / grad), h, true)
    } else {
        (0.0, h, true)
    }
}
