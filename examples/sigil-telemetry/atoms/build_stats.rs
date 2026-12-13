#[axiom_zero(no_unsafe)]
pub fn to_stats(x: NormalizedF64) -> Result<CalibrationStats, String> {
    if !x.0.is_finite() {
        return Err("non-finite telemetry sample".to_string());
    }
    Ok(CalibrationStats {
        mean: x.0,
        energy: x.0 * x.0,
        valid: true,
    })
}
