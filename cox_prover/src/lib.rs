pub mod ast;
pub mod coder;
pub mod neural;
pub mod parallel;

use ast::{neural_guided_prover, Expr, LossReport, Weights};
use neural::NeuralEngine;

pub struct CoxVerifier {
    samples: Vec<(f64, f64, f64)>,
    weights: Weights,
    brain: NeuralEngine,
}

impl CoxVerifier {
    pub fn new(epochs: usize) -> Self {
        let grid = [0.1, 0.3, 0.5, 0.7, 0.9];
        let mut samples = Vec::with_capacity(125);
        for &x in &grid {
            for &y in &grid {
                for &z in &grid {
                    samples.push((x, y, z));
                }
            }
        }
        let weights = Weights {
            w1: 2.0,
            w2: 2.0,
            w3: 1.5,
            w4: 1.0,
        };
        let mut brain = NeuralEngine::new();
        brain.train(&samples, &weights, epochs, 0.015, false);
        Self {
            samples,
            weights,
            brain,
        }
    }

    pub fn verify_formula_str(&self, formula: &str) -> String {
        match parse_formula(formula) {
            Ok(expr) => {
                let simp = expr.simplify();
                let r = simp.evaluate_cox(&self.samples, &self.weights);
                let status = if r.total < 1e-10 {
                    "VALID_LAW_QED"
                } else {
                    "FALSIFIED"
                };
                format!(
                    "[OBSERVATION:cox_verify] expr='{}' | status={} | L_Cox={:.8} | Bound={:.4}, Neg={:.4}, Conj={:.4}, Sym={:.4}",
                    simp, status, r.total, r.bound, r.neg, r.conj, r.sym
                )
            }
            Err(e) => format!("[OBSERVATION:cox_verify] parse_error='{}'", e),
        }
    }

    pub fn discover_laws(&self) -> Vec<(Expr, LossReport)> {
        neural_guided_prover(&self.samples, &self.weights, &self.brain)
    }

    pub fn predict_truth(&self, x: f64, y: f64) -> f64 {
        self.brain.predict(x, y)
    }
}

pub fn parse_formula(s: &str) -> Result<Expr, String> {
    let clean: String = s.chars().filter(|c| !c.is_whitespace()).collect();
    let mut p = Parser {
        chars: clean.as_bytes(),
        pos: 0,
    };
    let e = p.expr()?;
    if p.pos < p.chars.len() {
        Err("Trailing tokens".into())
    } else {
        Ok(e)
    }
}

struct Parser<'a> {
    chars: &'a [u8],
    pos: usize,
}
impl<'a> Parser<'a> {
    fn expr(&mut self) -> Result<Expr, String> {
        let mut n = self.term()?;
        while self.pos < self.chars.len()
            && (self.chars[self.pos] == b'+' || self.chars[self.pos] == b'-')
        {
            let op = self.chars[self.pos];
            self.pos += 1;
            let r = self.term()?;
            n = if op == b'+' {
                Expr::Add(Box::new(n), Box::new(r))
            } else {
                Expr::Sub(Box::new(n), Box::new(r))
            };
        }
        Ok(n)
    }
    fn term(&mut self) -> Result<Expr, String> {
        let mut n = self.power()?;
        while self.pos < self.chars.len()
            && (self.chars[self.pos] == b'*' || self.chars[self.pos] == b'/')
        {
            let op = self.chars[self.pos];
            self.pos += 1;
            let r = self.power()?;
            n = if op == b'*' {
                Expr::Mul(Box::new(n), Box::new(r))
            } else {
                Expr::Div(Box::new(n), Box::new(r))
            };
        }
        Ok(n)
    }
    fn power(&mut self) -> Result<Expr, String> {
        let base = self.factor()?;
        if self.pos < self.chars.len() && self.chars[self.pos] == b'^' {
            self.pos += 1;
            Ok(Expr::Pow(Box::new(base), Box::new(self.power()?)))
        } else {
            Ok(base)
        }
    }
    fn factor(&mut self) -> Result<Expr, String> {
        if self.pos >= self.chars.len() {
            return Err("Unexpected end".into());
        }
        for (kw, id) in [("min(", 0), ("max(", 1)] {
            if self.chars[self.pos..].starts_with(kw.as_bytes()) {
                self.pos += 4;
                let a = self.expr()?;
                if self.chars.get(self.pos) != Some(&b',') {
                    return Err("Expected ','".into());
                }
                self.pos += 1;
                let b = self.expr()?;
                if self.chars.get(self.pos) != Some(&b')') {
                    return Err("Expected ')'".into());
                }
                self.pos += 1;
                return Ok(if id == 0 {
                    Expr::Min(Box::new(a), Box::new(b))
                } else {
                    Expr::Max(Box::new(a), Box::new(b))
                });
            }
        }
        for (kw, id) in [("exp(", 0), ("ln(", 1)] {
            if self.chars[self.pos..].starts_with(kw.as_bytes()) {
                self.pos += kw.len();
                let a = self.expr()?;
                if self.chars.get(self.pos) != Some(&b')') {
                    return Err("Expected ')'".into());
                }
                self.pos += 1;
                return Ok(if id == 0 {
                    Expr::Exp(Box::new(a))
                } else {
                    Expr::Ln(Box::new(a))
                });
            }
        }
        match self.chars[self.pos] {
            b'(' => {
                self.pos += 1;
                let e = self.expr()?;
                if self.chars.get(self.pos) != Some(&b')') {
                    return Err("Unclosed '('".into());
                }
                self.pos += 1;
                Ok(e)
            }
            b'x' | b'X' => {
                self.pos += 1;
                Ok(Expr::VarX)
            }
            b'y' | b'Y' => {
                self.pos += 1;
                Ok(Expr::VarY)
            }
            c if c.is_ascii_digit() || c == b'.' => {
                let start = self.pos;
                while self.pos < self.chars.len()
                    && (self.chars[self.pos].is_ascii_digit() || self.chars[self.pos] == b'.')
                {
                    self.pos += 1;
                }
                let num_str = std::str::from_utf8(&self.chars[start..self.pos]).unwrap();
                num_str
                    .parse::<f64>()
                    .map(Expr::Num)
                    .map_err(|_| "Bad number".into())
            }
            c => Err(format!("Bad token '{}'", c as char)),
        }
    }
}
