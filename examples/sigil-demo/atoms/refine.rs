use axiom_zero::total_clamp_f64;

#[axiom_zero(no_unsafe)]
pub fn refine_prob(p: ProbabilityF64) -> ProbabilityF64 {
    let next = 0.5 * (p.0 + 0.5);
    ProbabilityF64(total_clamp_f64(next, 0.0, 1.0))
}
