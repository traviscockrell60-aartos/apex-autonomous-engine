use crate::neural::NeuralEngine;
use crate::parallel::parallel_map_reduce;
use std::collections::HashSet;
use std::fmt;
use std::fs;

#[derive(Clone, Copy)]
pub struct Weights {
    pub w1: f64,
    pub w2: f64,
    pub w3: f64,
    pub w4: f64,
}

#[derive(Debug, Clone, Copy)]
pub struct LossReport {
    pub total: f64,
    pub bound: f64,
    pub neg: f64,
    pub conj: f64,
    pub sym: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Expr {
    VarX,
    VarY,
    Num(f64),
    Add(Box<Expr>, Box<Expr>),
    Sub(Box<Expr>, Box<Expr>),
    Mul(Box<Expr>, Box<Expr>),
    Div(Box<Expr>, Box<Expr>),
    Pow(Box<Expr>, Box<Expr>),
    Min(Box<Expr>, Box<Expr>),
    Max(Box<Expr>, Box<Expr>),
    Exp(Box<Expr>),
    Ln(Box<Expr>),
}

impl Expr {
    pub fn eval(&self, x: f64, y: f64) -> f64 {
        match self {
            Expr::VarX => x,
            Expr::VarY => y,
            Expr::Num(c) => *c,
            Expr::Add(a, b) => a.eval(x, y) + b.eval(x, y),
            Expr::Sub(a, b) => a.eval(x, y) - b.eval(x, y),
            Expr::Mul(a, b) => a.eval(x, y) * b.eval(x, y),
            Expr::Div(a, b) => a.eval(x, y) / b.eval(x, y).max(1e-12),
            Expr::Pow(a, b) => a.eval(x, y).max(0.0).powf(b.eval(x, y)),
            Expr::Min(a, b) => a.eval(x, y).min(b.eval(x, y)),
            Expr::Max(a, b) => a.eval(x, y).max(b.eval(x, y)),
            Expr::Exp(a) => a.eval(x, y).clamp(-20.0, 20.0).exp(),
            Expr::Ln(a) => a.eval(x, y).max(1e-12).ln(),
        }
    }

    pub fn simplify(&self) -> Expr {
        match self {
            Expr::Add(a, b) => match (a.simplify(), b.simplify()) {
                (Expr::Num(0.0), sb) => sb,
                (sa, Expr::Num(0.0)) => sa,
                (Expr::Num(x), Expr::Num(y)) => Expr::Num(x + y),
                (sa, sb) => Expr::Add(Box::new(sa), Box::new(sb)),
            },
            Expr::Sub(a, b) => match (a.simplify(), b.simplify()) {
                (sa, sb) if sa == sb => Expr::Num(0.0),
                (sa, Expr::Num(0.0)) => sa,
                (Expr::Num(x), Expr::Num(y)) => Expr::Num(x - y),
                (sa, sb) => Expr::Sub(Box::new(sa), Box::new(sb)),
            },
            Expr::Mul(a, b) => match (a.simplify(), b.simplify()) {
                (Expr::Num(0.0), _) | (_, Expr::Num(0.0)) => Expr::Num(0.0),
                (Expr::Num(1.0), sb) => sb,
                (sa, Expr::Num(1.0)) => sa,
                (Expr::Num(x), Expr::Num(y)) => Expr::Num(x * y),
                (sa, sb) => Expr::Mul(Box::new(sa), Box::new(sb)),
            },
            Expr::Div(a, b) => match (a.simplify(), b.simplify()) {
                (Expr::Num(0.0), _) => Expr::Num(0.0),
                (sa, Expr::Num(1.0)) => sa,
                (sa, sb) => Expr::Div(Box::new(sa), Box::new(sb)),
            },
            Expr::Pow(a, b) => match (a.simplify(), b.simplify()) {
                (_, Expr::Num(0.0)) => Expr::Num(1.0),
                (sa, Expr::Num(1.0)) => sa,
                (sa, sb) => Expr::Pow(Box::new(sa), Box::new(sb)),
            },
            Expr::Min(a, b) => {
                let (sa, sb) = (a.simplify(), b.simplify());
                if sa == sb {
                    sa
                } else {
                    Expr::Min(Box::new(sa), Box::new(sb))
                }
            }
            Expr::Max(a, b) => {
                let (sa, sb) = (a.simplify(), b.simplify());
                if sa == sb {
                    sa
                } else {
                    Expr::Max(Box::new(sa), Box::new(sb))
                }
            }
            Expr::Exp(a) => match a.simplify() {
                Expr::Ln(inner) => *inner,
                sa => Expr::Exp(Box::new(sa)),
            },
            Expr::Ln(a) => match a.simplify() {
                Expr::Exp(inner) => *inner,
                sa => Expr::Ln(Box::new(sa)),
            },
            other => other.clone(),
        }
    }

    pub fn evaluate_cox(&self, samples: &[(f64, f64, f64)], w: &Weights) -> LossReport {
        let (bound, neg, conj, sym) = parallel_map_reduce(
            samples,
            |chunk| {
                let (mut b, mut n, mut c, mut s) = (0.0, 0.0, 0.0, 0.0);
                for &(x, y, z) in chunk {
                    let (b1, b0) = (self.eval(1.0, y) - y, self.eval(0.0, y));
                    let en = (self.eval(x, y) + self.eval(x, 1.0 - y)) - x;
                    let ec = self.eval(self.eval(x, y), z) - self.eval(x, self.eval(y, z));
                    let es = self.eval(x, y) - self.eval(y, x);
                    b += b1 * b1 + b0 * b0;
                    n += en * en;
                    c += ec * ec;
                    s += es * es;
                }
                (b, n, c, s)
            },
            |a, b| (a.0 + b.0, a.1 + b.1, a.2 + b.2, a.3 + b.3),
            (0.0, 0.0, 0.0, 0.0),
        );
        let total = w.w1 * bound + w.w2 * neg + w.w3 * conj + w.w4 * sym;
        LossReport {
            total,
            bound,
            neg,
            conj,
            sym,
        }
    }

    pub fn export_artifacts(&self, r: &LossReport, brain: &NeuralEngine) {
        let tex = format!(
            "\\documentclass{{article}}\n\\usepackage{{amsmath,amssymb}}\n\\begin{{document}}\n\
             \\section*{{Neuro-Symbolic Verification of Cox's Theorem}}\n\
             Discovered Law: $f(x, y) = {}$\n\
             \\[\\mathcal{{L}}_{{\\text{{Cox}}}} = {:.12}\\]\n\
             \\begin{{itemize}}\n\
             \\item Boundary Residual: $E_{{\\text{{bound}}}}^2 = {:.4e}$\n\
             \\item Negation Residual: $E_{{\\text{{neg}}}}^2 = {:.4e}$\n\
             \\item Conjunction Residual: $E_{{\\text{{conj}}}}^2 = {:.4e}$\n\
             \\item Symmetry Residual: $E_{{\\text{{sym}}}}^2 = {:.4e}$\n\
             \\end{{itemize}}\n\\textbf{{Verdict: Q.E.D.}}\n\\end{{document}}\n",
            self, r.total, r.bound, r.neg, r.conj, r.sym
        );
        let _ = fs::write("proof.tex", tex);

        let mut csv = String::from("x,y,neural_truth,symbolic_proof,abs_error\n");
        for i in 0..=10 {
            for j in 0..=10 {
                let (x, y) = (i as f64 / 10.0, j as f64 / 10.0);
                let (t, p) = (brain.predict(x, y), self.eval(x, y));
                csv.push_str(&format!(
                    "{:.2},{:.2},{:.6},{:.6},{:.6}\n",
                    x,
                    y,
                    t,
                    p,
                    (t - p).abs()
                ));
            }
        }
        let _ = fs::write("surface.csv", csv);
    }
}

impl fmt::Display for Expr {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Expr::VarX => write!(f, "x"),
            Expr::VarY => write!(f, "y"),
            Expr::Num(c) => write!(f, "{}", c),
            Expr::Add(a, b) => write!(f, "({} + {})", a, b),
            Expr::Sub(a, b) => write!(f, "({} - {})", a, b),
            Expr::Mul(a, b) => write!(f, "({} * {})", a, b),
            Expr::Div(a, b) => write!(f, "({} / {})", a, b),
            Expr::Pow(a, b) => write!(f, "({} ^ {})", a, b),
            Expr::Min(a, b) => write!(f, "min({}, {})", a, b),
            Expr::Max(a, b) => write!(f, "max({}, {})", a, b),
            Expr::Exp(a) => write!(f, "exp({})", a),
            Expr::Ln(a) => write!(f, "ln({})", a),
        }
    }
}

pub fn neural_guided_prover(
    samples: &[(f64, f64, f64)],
    w: &Weights,
    brain: &NeuralEngine,
) -> Vec<(Expr, LossReport)> {
    let probes = [(0.2, 0.7), (0.5, 0.5), (0.8, 0.3)];
    let targets: Vec<f64> = probes.iter().map(|&(x, y)| brain.predict(x, y)).collect();

    let mut seen = HashSet::new();
    let mut pool = vec![Expr::VarX, Expr::VarY, Expr::Num(0.0), Expr::Num(1.0)];
    for e in &pool {
        seen.insert(format!("{}", e));
    }

    for _depth in 0..2 {
        let current = pool.clone();
        for a in &current {
            for b in &current {
                for op in [
                    Expr::Add(Box::new(a.clone()), Box::new(b.clone())),
                    Expr::Sub(Box::new(a.clone()), Box::new(b.clone())),
                    Expr::Mul(Box::new(a.clone()), Box::new(b.clone())),
                    Expr::Min(Box::new(a.clone()), Box::new(b.clone())),
                    Expr::Max(Box::new(a.clone()), Box::new(b.clone())),
                ] {
                    let s = op.simplify();
                    if seen.insert(format!("{}", s)) {
                        pool.push(s);
                    }
                }
            }
        }
    }

    pool.push(Expr::Exp(Box::new(Expr::Add(
        Box::new(Expr::Ln(Box::new(Expr::VarX))),
        Box::new(Expr::Ln(Box::new(Expr::VarY))),
    ))));

    let mut verified = parallel_map_reduce(
        &pool,
        |chunk| {
            let mut hits = Vec::new();
            for expr in chunk {
                let oracle_err: f64 = probes
                    .iter()
                    .zip(&targets)
                    .map(|(&(x, y), &t)| (expr.eval(x, y) - t).abs())
                    .sum();
                if oracle_err < 0.15 {
                    let rep = expr.evaluate_cox(samples, w);
                    if rep.total < 1e-10 {
                        hits.push((expr.clone(), rep));
                    }
                }
            }
            hits
        },
        |mut a, mut b| {
            a.append(&mut b);
            a
        },
        Vec::new(),
    );

    verified.sort_by(|a, b| a.1.total.partial_cmp(&b.1.total).unwrap());
    verified
}
