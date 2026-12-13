// @sigil-node:classify_risk
// Source: atoms/classify_risk.rs
#![allow(dead_code, unused_imports)]
use axiom_zero::axiom_zero;
use crate::types::*;
use crate::externals::*;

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
