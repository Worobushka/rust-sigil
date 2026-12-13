use axiom_zero::{total_clamp_f64, total_div_f64};

#[axiom_zero(no_unsafe)]
pub fn normalize_signal(raw: RawF64) -> NormalizedF64 {
    let scaled = total_div_f64(raw.0, 100.0, 0.0);
    NormalizedF64(total_clamp_f64(scaled, -1.0, 1.0))
}
