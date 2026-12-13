#[axiom_zero(no_unsafe)]
pub fn apply_cayley(x: NormalizedF64) -> NormalizedF64 {
    math_ext_cayley_step(x)
}
