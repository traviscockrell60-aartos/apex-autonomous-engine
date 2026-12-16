mod config;
mod math_engine;
mod posix_rt;
mod provenance;
mod quant_nn;

use config::{load_mission_config, write_default_config};
use math_engine::*;
use posix_rt::*;
use provenance::*;
use quant_nn::QuantPerceptionNet;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

fn profile_neon_wcet(
    net: &QuantPerceptionNet,
    big_core: usize,
    heavy_passes: u64,
    c_hi_budget: f64,
) {
    let pin = pin_current_thread_to_core(big_core);
    let mut samples = Vec::with_capacity(20);
    for i in 0..20 {
        let cpu0 = thread_cpu_time_ns();
        let _ = net.infer_control_demand(i, false, heavy_passes);
        samples.push(thread_cpu_time_ns().saturating_sub(cpu0) as f64 / 1e6);
    }
    samples.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let (p50, p95, max) = (samples[10], samples[18], samples[19]);
    let w1 = wasserstein_w1_miss_prob(&samples, 0.35, c_hi_budget);
    println!("[NEON Profiler] Core {} | p50={:.3}ms | p95={:.3}ms | max={:.3}ms | W1-Miss(D={:.1}ms)={:.4e}", pin, p50, p95, max, c_hi_budget, w1);
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let cmd = args.get(1).map(|s| s.as_str()).unwrap_or("run");
    let arg2 = args.get(2).map(|s| s.as_str());
    let db = PathBuf::from("artos_provenance.db");
    let cores = thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(2);

    match cmd {
        "gen-config" => {
            let p = PathBuf::from(arg2.unwrap_or("mission_profile.cfg"));
            write_default_config(&p, cores).unwrap();
            println!("Generated: {}", p.display());
            return;
        }
        "reset-db" => {
            let _ = std::fs::remove_file(&db);
            println!("Reset DB.");
            return;
        }
        "audit-db" => {
            match load_db(&db).and_then(|b| verify_db(&b)) {
                Ok((n, r)) => println!("[AUDIT PASS] {} blocks verified | Root: {}", n, r),
                Err(e) => {
                    eprintln!("[AUDIT FAIL] {}", e);
                    std::process::exit(1);
                }
            }
            return;
        }
        "inspect" => {
            if let Err(e) = inspect_db(&db, arg2) {
                eprintln!("[INSPECT FAIL] {}", e);
                std::process::exit(1);
            }
            return;
        }
        "benchmark" | "verify" | "run" => {}
        _ => {
            println!("Usage: artos_kernel [gen-config | benchmark | verify | run | audit-db | inspect [FILTER] | reset-db]");
            return;
        }
    }

    let cfg_path = PathBuf::from(arg2.unwrap_or("mission_profile.cfg"));
    let cfg = load_mission_config(&cfg_path, cores).expect("Invalid mission config");
    let net = Arc::new(QuantPerceptionNet::new());
    let simd = if cfg!(target_arch = "aarch64") {
        "ARM64 NEON 128-bit SIMD"
    } else {
        "Portable Scalar INT8"
    };

    println!("=== 1. ARTOS v4.5 FORMAL CERTIFICATION ({}) ===", simd);
    profile_neon_wcet(&net, cores.saturating_sub(2), cfg.heavy_passes, 13.5);
    println!(
        "Freedman Martingale Tail  : {:.4e}",
        freedman_tail(7.2, 0.14, 0.9)
    );

    let a: Vec<f64> = (0..100).map(|k| 2.0 + 0.04 * k as f64).collect();
    let s1: Vec<f64> = (0..100)
        .map(|k| 1.5 * (0.1 * k as f64 - 0.6).max(0.0))
        .collect();
    let s2: Vec<f64> = (0..100)
        .map(|k| 2.0 * (0.1 * k as f64 - 0.4).max(0.0))
        .collect();
    let (bk, dl) = tropical_bounds(&a, &tropical_convolve(&s1, &s2), 0.1);
    println!(
        "(min,+) Tandem Calculus   : Backlog={:.2} | Delay={:.2}ms",
        bk, dl
    );

    for (n, c, lo, hi) in
        verify_amc_max(&cfg.tasks, &cfg.memguard).expect("AMC-max verification failed")
    {
        println!(
            "[AMC+MemGuard] Core {} | {:<14} | R_LO={:.2}ms | R_HI={:.2}ms",
            c, n, lo, hi
        );
    }
    if cmd == "verify" || cmd == "benchmark" {
        return;
    }

    println!(
        "\n=== 2. MULTI-CORE POSIX EXECUTION ({:.0} ms) ===",
        cfg.horizon_ms
    );
    let (logger, log_handle) = start_logger(db);
    let hi_mode = Arc::new(AtomicBool::new(false));
    let done_hi = Arc::new(AtomicUsize::new(0));
    let shed_lo = Arc::new(AtomicUsize::new(0));
    let total_ops = Arc::new(AtomicU64::new(0));
    let u_ai_bits = Arc::new(AtomicU64::new(1.50f64.to_bits()));
    let x_state = Arc::new(Mutex::new(0.45f64));
    let t0 = Instant::now();
    let (horizon, h_cyc, h_pass) = (cfg.horizon_ms, cfg.heavy_cycle, cfg.heavy_passes);

    let handles: Vec<_> = cfg.tasks.into_iter().map(|t| {
        let (hi, d_hi, s_lo, ops_acc, ub, xs, lg, nn) = (
            hi_mode.clone(), done_hi.clone(), shed_lo.clone(), total_ops.clone(),
            u_ai_bits.clone(), x_state.clone(), logger.clone(), net.clone()
        );
        thread::spawn(move || {
            let pin = pin_current_thread_to_core(t.core);
            let fifo = set_posix_fifo_priority(t.prio);
            lg.log(pin, &t.name, "INIT", format!("cpu={},fifo={},simd={}", current_cpu_id(), fifo, simd));

            for cyc in 0..(horizon / t.period) as usize {
                let rel = Duration::from_secs_f64(cyc as f64 * t.period / 1000.0);
                if rel > t0.elapsed() { thread::sleep(rel - t0.elapsed()); }
                if hi.load(Ordering::Acquire) && t.crit == Crit::Low {
                    s_lo.fetch_add(1, Ordering::Relaxed);
                    lg.log(pin, &t.name, "SHED_LO", format!("cyc={}", cyc));
                    continue;
                }
                let cpu0 = thread_cpu_time_ns();
                if t.name == "AI_Perception" {
                    let heavy = cyc == h_cyc;
                    let (u_ai, csum, ops) = nn.infer_control_demand(cyc, heavy, h_pass);
                    ops_acc.fetch_add(ops, Ordering::Relaxed);
                    ub.store(u_ai.to_bits(), Ordering::Release);
                    let cpu_ms = (thread_cpu_time_ns().saturating_sub(cpu0) as f64 / 1e6).max(0.001);
                    let gops = (ops as f64) / (cpu_ms * 1e6);
                    lg.log(pin, &t.name, "NEON_INT8", format!("cyc={},heavy={},cpu_ms={:.3},gops={:.2},u_ai={:.3},csum={}", cyc, heavy, cpu_ms, gops, u_ai, csum));
                    if cpu_ms > t.c_lo && !hi.swap(true, Ordering::AcqRel) {
                        println!("[Core {}] !! VESTAL SWITCH (LO -> HI) by NEON AI_Perception ({:.2}ms > {:.2}ms @ {:.2} GOPS)", pin, cpu_ms, t.c_lo, gops);
                        lg.log(pin, &t.name, "VESTAL_HI", format!("cpu={:.2},gops={:.2}", cpu_ms, gops));
                    }
                } else if t.name == "CBF_Actuator" {
                    while thread_cpu_time_ns().saturating_sub(cpu0) < (t.c_lo * 0.4 * 1e6) as u64 { std::hint::spin_loop(); }
                    let u_nom = f64::from_bits(ub.load(Ordering::Acquire));
                    let mut x = xs.lock().unwrap();
                    let (u_safe, h, cl) = cbf_filter(*x, u_nom);
                    *x += u_safe * (t.period / 1000.0);
                    lg.log(pin, &t.name, "CBF", format!("x={:.3},h={:.3},u_ai={:.2},u_safe={:.2},clamp={}", *x, h, u_nom, u_safe, cl));
                } else {
                    while thread_cpu_time_ns().saturating_sub(cpu0) < (t.c_lo * 0.55 * 1e6) as u64 { std::hint::spin_loop(); }
                }
                if t.crit == Crit::High { d_hi.fetch_add(1, Ordering::Relaxed); }
            }
        })
    }).collect();

    for h in handles {
        let _ = h.join();
    }
    drop(logger);
    let blocks = log_handle.join().unwrap();
    let (cnt, root) = verify_db(&blocks).unwrap();
    let cert = export_cert(&blocks);
    println!("\n=== 3. TELEMETRY & PROVENANCE ===");
    println!(
        "INT8 Tensor Ops : {:.2} M-Ops | HI Jobs: {} | LO Shed: {} | Safe x: {:.4}",
        total_ops.load(Ordering::Relaxed) as f64 / 1e6,
        done_hi.load(Ordering::Relaxed),
        shed_lo.load(Ordering::Relaxed),
        *x_state.lock().unwrap()
    );
    println!(
        "SHA-256 Chain   : VERIFIED ({} blocks) | Root: {}",
        cnt, root
    );
    println!("Certificate     : {}", cert.display());
}
