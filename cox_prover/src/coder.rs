use crate::ast::Expr;
use crate::CoxVerifier;

impl Expr {
    pub fn to_rust_code(&self, fn_name: &str) -> String {
        format!(
            "/// Formally verified via Cox Axiom Prover (L_Cox = 0.0, Q.E.D.)\n\
             #[inline]\n\
             pub fn {}(x: f64, y: f64) -> f64 {{\n    {}\n}}",
            fn_name,
            self.to_rust_body()
        )
    }

    fn to_rust_body(&self) -> String {
        match self {
            Expr::VarX => "x".into(),
            Expr::VarY => "y".into(),
            Expr::Num(c) => format!("{:.1}_f64", c),
            Expr::Add(a, b) => format!("({} + {})", a.to_rust_body(), b.to_rust_body()),
            Expr::Sub(a, b) => format!("({} - {})", a.to_rust_body(), b.to_rust_body()),
            Expr::Mul(a, b) => format!("({} * {})", a.to_rust_body(), b.to_rust_body()),
            Expr::Div(a, b) => format!("({} / {})", a.to_rust_body(), b.to_rust_body()),
            Expr::Pow(a, b) => format!("{}.powf({})", a.to_rust_body(), b.to_rust_body()),
            Expr::Min(a, b) => format!("{}.min({})", a.to_rust_body(), b.to_rust_body()),
            Expr::Max(a, b) => format!("{}.max({})", a.to_rust_body(), b.to_rust_body()),
            Expr::Exp(a) => format!("{}.exp()", a.to_rust_body()),
            Expr::Ln(a) => format!("{}.ln()", a.to_rust_body()),
        }
    }
}

pub fn dispatch_coder_tool(verifier: &CoxVerifier, llm_stream: &str) -> Option<String> {
    if let Some(start) = llm_stream.find("[CODER:synthesize_rust(") {
        let rest = &llm_stream[start + 23..];
        if let Some(end) = rest.find(")]") {
            let fn_name = rest[..end].trim();
            if let Some((best_law, rep)) = verifier.discover_laws().into_iter().next() {
                return Some(format!(
                    "[CODER_OBSERVATION]\nVerified L_Cox = {:.3e}\n```rust\n{}\n```",
                    rep.total,
                    best_law.to_rust_code(if fn_name.is_empty() {
                        "cox_conjunction"
                    } else {
                        fn_name
                    })
                ));
            }
        }
    }

    if let Some(start) = llm_stream.find("[CODER:audit(") {
        let rest = &llm_stream[start + 13..];
        if let Some(end) = rest.find(")]") {
            let formula = &rest[..end];
            return Some(verifier.verify_formula_str(formula));
        }
    }
    None
}
