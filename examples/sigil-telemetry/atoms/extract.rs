#[axiom_zero(no_unsafe)]
pub fn extract_batch(batch: TelemetryBatch) -> (Vec<f64>, f64) {
    (batch.samples, batch.gain)
}
