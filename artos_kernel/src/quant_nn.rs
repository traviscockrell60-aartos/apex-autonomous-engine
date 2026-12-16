pub struct QuantLinear {
    pub in_dim: usize,
    pub out_dim: usize,
    pub weights: Vec<i8>,
    pub bias: Vec<i32>,
    pub shift: u32,
}

impl QuantLinear {
    pub fn new_deterministic(in_dim: usize, out_dim: usize, seed: u64, shift: u32) -> Self {
        assert!(in_dim.is_multiple_of(16));
        let mut state = seed;
        let mut weights = Vec::with_capacity(in_dim * out_dim);
        for _ in 0..(in_dim * out_dim) {
            state = state.wrapping_mul(6364136223846793005).wrapping_add(1);
            weights.push(((state >> 56) as i8).clamp(-64, 64));
        }
        let bias = (0..out_dim).map(|i| ((i as i32 % 7) - 3) * 16).collect();
        Self {
            in_dim,
            out_dim,
            weights,
            bias,
            shift,
        }
    }

    #[cfg(target_arch = "aarch64")]
    #[inline(never)]
    pub fn forward_relu(&self, input: &[i8], output: &mut [i8]) {
        use std::arch::aarch64::*;
        unsafe {
            for o in 0..self.out_dim {
                let row = &self.weights[o * self.in_dim..(o + 1) * self.in_dim];
                let mut acc32 = vdupq_n_s32(0);
                let mut i = 0;
                while i < self.in_dim {
                    let w_vec = vld1q_s8(row.as_ptr().add(i));
                    let x_vec = vld1q_s8(input.as_ptr().add(i));
                    acc32 = vpadalq_s16(acc32, vmull_s8(vget_low_s8(w_vec), vget_low_s8(x_vec)));
                    acc32 = vpadalq_s16(acc32, vmull_high_s8(w_vec, x_vec));
                    i += 16;
                }
                output[o] = (self.bias[o].wrapping_add(vaddvq_s32(acc32)) >> self.shift)
                    .clamp(0, 127) as i8;
            }
        }
    }

    #[cfg(not(target_arch = "aarch64"))]
    #[inline(never)]
    pub fn forward_relu(&self, input: &[i8], output: &mut [i8]) {
        for o in 0..self.out_dim {
            let row = &self.weights[o * self.in_dim..(o + 1) * self.in_dim];
            let mut acc: i32 = self.bias[o];
            for i in 0..self.in_dim {
                acc = acc.wrapping_add((row[i] as i32) * (input[i] as i32));
            }
            output[o] = (acc >> self.shift).clamp(0, 127) as i8;
        }
    }
}

pub struct QuantPerceptionNet {
    pub fast_l1: QuantLinear,
    pub fast_l2: QuantLinear,
    pub heavy_l1: QuantLinear,
    pub heavy_l2: QuantLinear,
}

impl QuantPerceptionNet {
    pub fn new() -> Self {
        Self {
            fast_l1: QuantLinear::new_deterministic(256, 256, 0x1337_CAFE, 8),
            fast_l2: QuantLinear::new_deterministic(256, 64, 0xDEAD_BEEF, 8),
            heavy_l1: QuantLinear::new_deterministic(512, 512, 0xABCD_1234, 9),
            heavy_l2: QuantLinear::new_deterministic(512, 128, 0x9876_5432, 9),
        }
    }

    pub fn infer_control_demand(
        &self,
        cycle: usize,
        high_density_frame: bool,
        heavy_passes: u64,
    ) -> (f64, i32, u64) {
        if !high_density_frame {
            let inp: Vec<i8> = (0..256).map(|i| (((i + cycle) % 63) as i8) - 31).collect();
            let (mut h1, mut out, passes) = (vec![0i8; 256], vec![0i8; 64], 12u64);
            for _ in 0..passes {
                self.fast_l1.forward_relu(&inp, &mut h1);
                self.fast_l2.forward_relu(&h1, &mut out);
            }
            let ops = passes * ((256 * 256 + 256 * 64) as u64) * 2;
            let csum: i32 = out.iter().map(|&v| v as i32).sum();
            (1.45 + ((csum.abs() % 40) as f64) * 0.01, csum, ops)
        } else {
            let inp: Vec<i8> = (0..512)
                .map(|i| (((i * 3 + cycle) % 95) as i8) - 47)
                .collect();
            let (mut h1, mut out) = (vec![0i8; 512], vec![0i8; 128]);
            for _ in 0..heavy_passes {
                self.heavy_l1.forward_relu(&inp, &mut h1);
                self.heavy_l2.forward_relu(&h1, &mut out);
            }
            let ops = heavy_passes * ((512 * 512 + 512 * 128) as u64) * 2;
            let csum: i32 = out.iter().map(|&v| v as i32).sum();
            (1.95 + ((csum.abs() % 25) as f64) * 0.01, csum, ops)
        }
    }
}
