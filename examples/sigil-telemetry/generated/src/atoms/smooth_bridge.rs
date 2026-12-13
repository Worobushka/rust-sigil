// @sigil-node:smooth_bridge
// Source: atoms/smooth_bridge.rs
#![allow(dead_code, unused_imports)]
use axiom_zero::axiom_zero;
use crate::types::*;
use crate::externals::*;

#[axiom_zero(no_unsafe)]
pub fn apply_smooth(x: NormalizedF64) -> NormalizedF64 {
    signal_ext_window_smooth(x)
}
