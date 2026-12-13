#[axiom_zero(no_unsafe)]
pub fn apply_smooth(x: NormalizedF64) -> NormalizedF64 {
    signal_ext_window_smooth(x)
}
