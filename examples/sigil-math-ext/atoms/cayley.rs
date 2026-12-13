use axiom_zero::{total_clamp_f64, total_div_f64};

#[axiom_zero(no_unsafe)]
pub fn cayley_step(x: NormalizedF64) -> NormalizedF64 {
    let v = total_clamp_f64(x.0, -1.0, 1.0);
    let num = 1.0 - v * v;
    let den = 1.0 + v * v;
    NormalizedF64(total_div_f64(num, den, 0.0))
}
