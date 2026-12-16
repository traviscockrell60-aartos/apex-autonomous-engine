use cox_prover::ast::{neural_guided_prover, Weights};
use cox_prover::neural::NeuralEngine;
use cox_prover::{parse_formula, CoxVerifier};
use std::env;
use std::fs;
use std::io::{self, Write};
use std::thread;
use std::time::Instant;

fn main() {
    let args: Vec<String> = env::args().collect();
    let mut w = Weights {
        w1: 2.0,
        w2: 2.0,
        w3: 1.5,
        w4: 1.0,
    };
    let mut epochs = 2500_usize;

    // Fast non-interactive single-shot flags for AI scripts & LLMs
    for i in 1..args.len() {
        match args[i].as_str() {
            "--verify" => {
                if let Some(formula) = args.get(i + 1) {
                    let v = CoxVerifier::new(400);
                    println!("{}", v.verify_formula_str(formula));
                    return;
                }
            }
            "--rust" => {
                if let Some(formula) = args.get(i + 1) {
                    match parse_formula(formula) {
                        Ok(e) => println!("{}", e.simplify().to_rust_code("verified_cox_op")),
                        Err(err) => eprintln!("Parse Error: {}", err),
                    }
                    return;
                }
            }
            "--discover" => {
                let v = CoxVerifier::new(800);
                for (law, rep) in v.discover_laws().iter().take(5) {
                    println!("f(x, y) = {} | L_Cox = {:.3e} | Q.E.D.", law, rep.total);
                }
                return;
            }
            _ => {}
        }
        if let Some(v) = args.get(i + 1).and_then(|s| s.parse::<f64>().ok()) {
            match args[i].as_str() {
                "--w1" => w.w1 = v,
                "--w2" => w.w2 = v,
                "--w3" => w.w3 = v,
                "--w4" => w.w4 = v,
                "--epochs" => epochs = v as usize,
                _ => {}
            }
        }
    }

    let grid = [0.08, 0.2, 0.32, 0.44, 0.56, 0.68, 0.8, 0.92];
    let mut samples = Vec::with_capacity(512);
    for &x in &grid {
        for &y in &grid {
            for &z in &grid {
                samples.push((x, y, z));
            }
        }
    }

    let cores = thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(1);
    println!(
        "=== PHASE 1: MULTI-CORE NEURAL TRUTH ({} CORES, N={}) ===",
        cores,
        samples.len()
    );
    let t0 = Instant::now();
    let mut brain = NeuralEngine::new();
    brain.train(&samples, &w, epochs, 0.015, true);
    println!("Converged {} epochs in {:.2?}", epochs, t0.elapsed());

    println!("\n=== PHASE 2: NEURAL-GUIDED SYMBOLIC PROVER ===");
    let t1 = Instant::now();
    let laws = neural_guided_prover(&samples, &w, &brain);
    println!(
        "Verified {} exact laws in {:.2?}:",
        laws.len(),
        t1.elapsed()
    );
    for (i, (law, rep)) in laws.iter().enumerate() {
        println!(
            "  [Law #{}] f(x, y) = {}  (L_Cox = {:.3e})",
            i + 1,
            law,
            rep.total
        );
    }

    if let Some((best, rep)) = laws.first() {
        best.export_artifacts(rep, &brain);
        println!("Exported LaTeX proof ('proof.tex') & 3D grid ('surface.csv').");
    }

    println!("\n=== PHASE 3: INTERACTIVE AUDITOR ===");
    println!("Commands: 'export' | 'rust <formula>' | 'quit'");
    let stdin = io::stdin();
    loop {
        print!("f(x, y) = ");
        io::stdout().flush().unwrap();
        let mut inp = String::new();
        if stdin.read_line(&mut inp).is_err() {
            break;
        }
        let cmd = inp.trim();
        if cmd == "quit" || cmd == "exit" {
            break;
        }
        if cmd == "export" {
            match (
                fs::copy("proof.tex", "/sdcard/Download/proof.tex"),
                fs::copy("surface.csv", "/sdcard/Download/surface.csv"),
            ) {
                (Ok(_), Ok(_)) => {
                    println!("  Copied proof.tex & surface.csv to /sdcard/Download/\n")
                }
                _ => println!("  Run 'termux-setup-storage' first to enable /sdcard access.\n"),
            }
            continue;
        }
        if let Some(formula) = cmd.strip_prefix("rust ") {
            match parse_formula(formula) {
                Ok(e) => println!("\n{}\n", e.simplify().to_rust_code("verified_op")),
                Err(err) => println!("  Error: {}\n", err),
            }
            continue;
        }
        if cmd.is_empty() {
            continue;
        }
        match parse_formula(cmd) {
            Ok(e) => {
                let s = e.simplify();
                let r = s.evaluate_cox(&samples, &w);
                println!(
                    "  {} -> L_Cox: {:.8} (B={:.4}, N={:.4}, C={:.4}, S={:.4})\n",
                    s, r.total, r.bound, r.neg, r.conj, r.sym
                );
            }
            Err(err) => println!("  Error: {}\n", err),
        }
    }
}
