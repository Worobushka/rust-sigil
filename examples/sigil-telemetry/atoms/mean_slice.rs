use axiom_zero::total_div_f64;

#[axiom_zero(no_unsafe)]
pub fn compute_mean(xs: &[f64]) -> RawF64 {
    let sum: f64 = xs.iter().copied().sum();
    RawF64(total_div_f64(sum, xs.len() as f64, 0.0))
}
