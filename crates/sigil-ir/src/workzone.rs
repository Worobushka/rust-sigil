use axiom_zero::axiom_zero;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum PinTag {
    ImplementAtom,
    FixHole,
    LockSpec,
    AddAdapter,
    SplitComposite,
    CutEdge,
    UpdateDoc,
    ModifySpec,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PinStatus {
    Open,
    Resolved,
    BlockedByBreaker,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentPin {
    pub id: String,
    #[serde(default)]
    pub target_node: Option<String>,
    #[serde(default)]
    pub target_container: Option<String>,
    pub tag: PinTag,
    pub note: String,
    pub status: PinStatus,
    #[serde(default)]
    pub created_at_epoch: u64,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PinBoard {
    #[serde(default)]
    pub pins: Vec<AgentPin>,
}

/// Scoped execution pen (WorkZone) restricting which nodes an AI agent may modify.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkZone {
    #[serde(default)]
    pub active: bool,
    #[serde(default)]
    pub writable_nodes: Vec<String>,
    #[serde(default)]
    pub locked_nodes: Vec<String>,
    #[serde(default)]
    pub allow_verifier_edit: bool,
}

#[axiom_zero(no_unsafe)]
impl WorkZone {
    pub fn is_writable(&self, node_id: &str, is_verifier: bool, locked_spec: bool) -> Result<(), String> {
        if is_verifier && !self.allow_verifier_edit {
            return Err(format!(
                "Node `{node_id}` is marked #Verifier (read-only). Requires explicit [MODIFY_SPEC] pin."
            ));
        }
        if locked_spec && !self.allow_verifier_edit {
            return Err(format!(
                "Node `{node_id}` has locked_spec=true. Unlock spec or add [MODIFY_SPEC] pin."
            ));
        }
        if self.locked_nodes.iter().any(|x| x == node_id) {
            return Err(format!("Node `{node_id}` is explicitly locked in WorkZone."));
        }
        if self.active && !self.writable_nodes.iter().any(|x| x == node_id) {
            return Err(format!(
                "Node `{node_id}` is outside active WorkZone writable boundaries."
            ));
        }
        Ok(())
    }
}

/// Circuit breaker preventing AI loops: stops after 2 identical error hashes or 3 consecutive failures.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CircuitBreaker {
    #[serde(default = "default_max_failures")]
    pub max_consecutive_failures: usize,
    #[serde(default = "default_max_same_hash")]
    pub max_same_error_hash: usize,
    #[serde(default)]
    pub consecutive_failures: usize,
    #[serde(default)]
    pub error_hash_counts: BTreeMap<String, usize>,
    #[serde(default)]
    pub tripped: bool,
    #[serde(default)]
    pub tripped_reason: Option<String>,
}

fn default_max_failures() -> usize {
    3
}

fn default_max_same_hash() -> usize {
    2
}

#[axiom_zero(no_unsafe)]
impl Default for CircuitBreaker {
    fn default() -> Self {
        Self {
            max_consecutive_failures: 3,
            max_same_error_hash: 2,
            consecutive_failures: 0,
            error_hash_counts: BTreeMap::new(),
            tripped: false,
            tripped_reason: Option::default(),
        }
    }
}

#[axiom_zero(no_unsafe)]
impl CircuitBreaker {
    pub fn record_success(&mut self) {
        self.consecutive_failures = 0;
        self.error_hash_counts.clear();
        self.tripped = false;
        self.tripped_reason = Option::default();
    }

    /// Returns `true` if the breaker is now tripped and execution must stop.
    pub fn record_failure(&mut self, error_hash: &str, summary: &str) -> bool {
        self.consecutive_failures = self.consecutive_failures.saturating_add(1);
        let entry = self
            .error_hash_counts
            .entry(error_hash.to_string())
            .or_insert(0);
        *entry = entry.saturating_add(1);
        let same_count = *entry;

        if same_count >= self.max_same_error_hash {
            self.tripped = true;
            self.tripped_reason = Some(format!(
                "Repeated identical error hash `{error_hash}` ({same_count}x): {summary}"
            ));
            return true;
        }
        if self.consecutive_failures >= self.max_consecutive_failures {
            self.tripped = true;
            self.tripped_reason = Some(format!(
                "Reached {} consecutive failures in WorkZone: {summary}",
                self.consecutive_failures
            ));
            return true;
        }
        false
    }
}

/// Append-only transaction log entry stored in `.sigil/ledger.jsonl`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LedgerEntry {
    pub seq: u64,
    pub timestamp_epoch: u64,
    pub actor: String,
    pub action: String,
    pub node_id: String,
    #[serde(default)]
    pub pin_id: Option<String>,
    pub prev_body_hash: String,
    pub new_body_hash: String,
    pub prev_level: usize,
    pub new_level: usize,
    pub ast_delta: i64,
    pub passed: bool,
    pub reason: String,
    #[serde(default)]
    pub error_hash: Option<String>,
    #[serde(default)]
    pub passed_tests_count: usize,
    #[serde(default)]
    pub proved_nodes_count: usize,
}

/// Detects A -> B -> A oscillation loops for a given node over recent ledger history.
#[axiom_zero(no_unsafe)]
pub fn detect_oscillation(entries: &[LedgerEntry], node_id: &str, candidate_hash: &str) -> bool {
    let mut recent: Vec<&LedgerEntry> = entries
        .iter()
        .rev()
        .filter(|e| e.node_id == node_id)
        .take(6)
        .collect();
    if recent.len() < 2 {
        return false;
    }
    let latest_hash = recent
        .first()
        .map(|e| e.new_body_hash.as_str())
        .unwrap_or("");
    recent.remove(0);
    if candidate_hash == latest_hash {
        return true;
    }
    recent
        .iter()
        .any(|e| e.new_body_hash == candidate_hash || e.prev_body_hash == candidate_hash)
}

/// Anti-Regression Ratchet: forbids silently decreasing passing tests or proved Lean-backed nodes.
#[axiom_zero(no_unsafe)]
pub fn check_anti_regression_ratchet(
    prev_tests: usize,
    next_tests: usize,
    prev_proved: usize,
    next_proved: usize,
) -> Result<(), String> {
    if next_tests < prev_tests {
        return Err(format!(
            "ANTI-REGRESSION RATCHET: passing tests dropped ({prev_tests} -> {next_tests})."
        ));
    }
    if next_proved < prev_proved {
        return Err(format!(
            "ANTI-REGRESSION RATCHET: proved nodes without sorry dropped ({prev_proved} -> {next_proved})."
        ));
    }
    Ok(())
}