use crate::ast::Weights;
use crate::parallel::parallel_map_reduce;
use std::f64::consts::PI;

const H: usize = 16;

pub struct NeuralEngine {
    w1_x: [f64; H],
    w1_y: [f64; H],
    b1: [f64; H],
    w2: [f64; H],
    b2: f64,
}

#[derive(Default, Clone, Copy)]
struct Grads {
    w1_x: [f64; H],
    w1_y: [f64; H],
    b1: [f64; H],
    w2: [f64; H],
    b2: f64,
    loss: f64,
}

impl Grads {
    fn merge(mut self, o: Self) -> Self {
        for j in 0..H {
            self.w1_x[j] += o.w1_x[j];
            self.w1_y[j] += o.w1_y[j];
            self.b1[j] += o.b1[j];
            self.w2[j] += o.w2[j];
        }
        self.b2 += o.b2;
        self.loss += o.loss;
        self
    }
}

impl Default for NeuralEngine {
    fn default() -> Self {
        Self::new()
    }
}

impl NeuralEngine {
    pub fn new() -> Self {
        let (mut w1_x, mut w1_y, mut b1, mut w2) = ([0.0; H], [0.0; H], [0.0; H], [0.0; H]);
        for j in 0..H {
            let jf = j as f64;
            w1_x[j] = ((jf + 1.0) * 0.41).sin() * 0.75;
            w1_y[j] = ((jf + 2.0) * 0.67).cos() * 0.75;
            b1[j] = 0.03 * (jf - 7.5);
            w2[j] = ((jf + 3.0) * 0.31).sin() * 0.45;
        }
        Self {
            w1_x,
            w1_y,
            b1,
            w2,
            b2: 0.02,
        }
    }

    #[inline]
    fn forward_cache(&self, x: f64, y: f64) -> (f64, [f64; H]) {
        let (mut h, mut out) = ([0.0; H], self.b2);
        for j in 0..H {
            h[j] = (x * self.w1_x[j] + y * self.w1_y[j] + self.b1[j]).tanh();
            out += h[j] * self.w2[j];
        }
        (out, h)
    }

    #[inline]
    pub fn predict(&self, x: f64, y: f64) -> f64 {
        self.forward_cache(x, y).0
    }

    #[inline]
    fn backward(&self, x: f64, y: f64, d_out: f64, g: &mut Grads) -> (f64, f64) {
        let (_, h) = self.forward_cache(x, y);
        g.b2 += d_out;
        let (mut dx, mut dy) = (0.0, 0.0);
        for j in 0..H {
            g.w2[j] += d_out * h[j];
            let dp = d_out * self.w2[j] * (1.0 - h[j] * h[j]);
            g.b1[j] += dp;
            g.w1_x[j] += dp * x;
            g.w1_y[j] += dp * y;
            dx += dp * self.w1_x[j];
            dy += dp * self.w1_y[j];
        }
        (dx, dy)
    }

    pub fn train(
        &mut self,
        samples: &[(f64, f64, f64)],
        w: &Weights,
        epochs: usize,
        max_lr: f64,
        verbose: bool,
    ) {
        let (mut m, mut v) = (Grads::default(), Grads::default());
        for ep in 1..=epochs {
            let lr =
                1e-5 + 0.5 * (max_lr - 1e-5) * (1.0 + (PI * (ep as f64) / (epochs as f64)).cos());
            let g = parallel_map_reduce(
                samples,
                |chunk| {
                    let mut lg = Grads::default();
                    for &(x, y, z) in chunk {
                        let (b1, b0) = (self.predict(1.0, y) - y, self.predict(0.0, y));
                        lg.loss += w.w1 * (b1 * b1 + b0 * b0);
                        self.backward(1.0, y, 2.0 * w.w1 * b1, &mut lg);
                        self.backward(0.0, y, 2.0 * w.w1 * b0, &mut lg);

                        let (fxy, fxny) = (self.predict(x, y), self.predict(x, 1.0 - y));
                        let en = fxy + fxny - x;
                        lg.loss += w.w2 * en * en;
                        self.backward(x, y, 2.0 * w.w2 * en, &mut lg);
                        self.backward(x, 1.0 - y, 2.0 * w.w2 * en, &mut lg);

                        let fyz = self.predict(y, z);
                        let ec = self.predict(fxy, z) - self.predict(x, fyz);
                        lg.loss += w.w3 * ec * ec;
                        let (dfxy, _) = self.backward(fxy, z, 2.0 * w.w3 * ec, &mut lg);
                        self.backward(x, y, dfxy, &mut lg);
                        let (_, dfyz) = self.backward(x, fyz, -2.0 * w.w3 * ec, &mut lg);
                        self.backward(y, z, dfyz, &mut lg);

                        let es = fxy - self.predict(y, x);
                        lg.loss += w.w4 * es * es;
                        self.backward(x, y, 2.0 * w.w4 * es, &mut lg);
                        self.backward(y, x, -2.0 * w.w4 * es, &mut lg);
                    }
                    lg
                },
                Grads::merge,
                Grads::default(),
            );

            let (bc1, bc2) = (
                1.0 - 0.9_f64.powi(ep as i32),
                1.0 - 0.999_f64.powi(ep as i32),
            );
            let upd = |p: &mut f64, gr: f64, mv: &mut f64, vv: &mut f64| {
                *mv = 0.9 * (*mv) + 0.1 * gr;
                *vv = 0.999 * (*vv) + 0.001 * gr * gr;
                *p -= lr * (*mv / bc1) / ((*vv / bc2).sqrt() + 1e-8);
            };
            for j in 0..H {
                upd(&mut self.w1_x[j], g.w1_x[j], &mut m.w1_x[j], &mut v.w1_x[j]);
                upd(&mut self.w1_y[j], g.w1_y[j], &mut m.w1_y[j], &mut v.w1_y[j]);
                upd(&mut self.b1[j], g.b1[j], &mut m.b1[j], &mut v.b1[j]);
                upd(&mut self.w2[j], g.w2[j], &mut m.w2[j], &mut v.w2[j]);
            }
            upd(&mut self.b2, g.b2, &mut m.b2, &mut v.b2);
            if verbose && (ep % 500 == 0 || ep == 1) {
                println!("Epoch {:4} | Multi-Core L_Cox = {:.12}", ep, g.loss);
            }
        }
    }
}
