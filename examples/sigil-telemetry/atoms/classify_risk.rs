#[axiom_zero(no_unsafe)]
pub fn classify_risk(
    stats: Result<CalibrationStats, String>,
    limit: ThresholdF64,
    margin: f64,
) -> RiskVerdict {
    match stats {
        Err(msg) => RiskVerdict::Fault(msg),
        Ok(st) => {
            if !st.valid || st.energy > limit.0 {
                RiskVerdict::Fault("energy_exceeds_limit".to_string())
            } else if st.energy > (limit.0 - margin) {
                RiskVerdict::Warning(st.energy)
            } else {
                RiskVerdict::Safe(st.energy)
            }
        }
    }
}
