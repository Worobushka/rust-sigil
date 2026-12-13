use axiom_zero::total_clamp_f64;

#[axiom_zero(no_unsafe)]
pub fn stabilize_stats(res: Result<CalibrationStats, String>) -> Result<CalibrationStats, String> {
    match res {
        Ok(st) => {
            let m = total_clamp_f64(0.8 * st.mean + 0.1, -1.0, 1.0);
            Ok(CalibrationStats {
                mean: m,
                energy: m * m,
                valid: st.valid,
            })
        }
        Err(e) => Err(e),
    }
}
