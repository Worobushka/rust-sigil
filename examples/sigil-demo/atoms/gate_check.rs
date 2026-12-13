#[axiom_zero(no_unsafe)]
pub fn threshold_gate(p: ProbabilityF64, thresh: ProbabilityF64) -> bool {
    p.0 >= thresh.0
}
