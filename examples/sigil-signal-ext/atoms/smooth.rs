use axiom_zero::total_clamp_f64;

#[axiom_zero(no_unsafe)]
pub fn window_smooth(x: NormalizedF64) -> NormalizedF64 {
    NormalizedF64(total_clamp_f64(x.0 * 0.85, -1.0, 1.0))
}
