//! Required-job enforcement (shared enforcement contract v1): the resolved
//! invocation context, typed skip reasons and the one pure evaluator that
//! early call completion, the final summary, history, the run record and
//! parent propagation all read. Nothing here parses result messages.

use crate::config::Partition;
use crate::runner::{JobResult, Status};
use serde::Serialize;

/// Why a skipped result did not run, recorded where the scheduler or the
/// job decided it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SkipReason {
    /// The job's condition (expression or shell) was false.
    Condition,
    /// A dependency did not pass.
    Dependency,
    /// An enabled fail-fast policy stopped new work.
    FailFast,
}

/// Why a required instance is unmet, in the contract's spelling.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Reason {
    Failed,
    TimedOut,
    Cancelled,
    SkippedCondition,
    SkippedDependency,
    SkippedFailFast,
    NoCommandExecuted,
    CallNoEvidence,
}

impl From<SkipReason> for Reason {
    fn from(reason: SkipReason) -> Self {
        match reason {
            SkipReason::Condition => Self::SkippedCondition,
            SkipReason::Dependency => Self::SkippedDependency,
            SkipReason::FailFast => Self::SkippedFailFast,
        }
    }
}

/// The invocation's scope, inherited by every descendant from the root.
/// Priority when several apply: diagnostic, retry, selected, full.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Scope {
    Diagnostic,
    Retry,
    Selected,
    Full,
}

impl Scope {
    pub fn of(diagnostic: bool, retry: bool, selected: bool) -> Self {
        if diagnostic {
            Self::Diagnostic
        } else if retry {
            Self::Retry
        } else if selected {
            Self::Selected
        } else {
            Self::Full
        }
    }
}

/// Which config layers the caller allowed. Only the caller sets it, never a
/// config file.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConfigMode {
    /// Base, then repo, then local (local skipped in CI and on Sprites).
    #[default]
    Layered,
    /// `--base-only`: ignore both sibling layers.
    BaseOnly,
    /// `--reject-overrides`: fail before execution if a layer would apply.
    RejectOverrides,
}

impl ConfigMode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Layered => "layered",
            Self::BaseOnly => "base_only",
            Self::RejectOverrides => "reject_overrides",
        }
    }
}

/// Each layer's state, as `config_layers::LayerState::as_str` spells it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, serde::Deserialize)]
pub struct Layers {
    pub base: String,
    pub repo: String,
    pub local: String,
}

impl Default for Layers {
    fn default() -> Self {
        Self {
            base: "applied".into(),
            repo: "absent".into(),
            local: "absent".into(),
        }
    }
}

/// `execution`, emitted by every new summary and history record.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Execution {
    pub scope: Scope,
    pub root_run_id: String,
    pub config_mode: ConfigMode,
    pub config_layers: Layers,
}

/// Where the required names came from. `cli` is only ever set on the root.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Sources {
    pub config: Vec<String>,
    pub cli: Vec<String>,
}

impl Sources {
    /// The unique union in first-seen order, config first.
    pub fn required(&self) -> Vec<String> {
        let mut required: Vec<String> = Vec::new();
        for name in self.config.iter().chain(&self.cli) {
            if !required.contains(name) {
                required.push(name.clone());
            }
        }
        required
    }
}

/// One invocation's requirement policy.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Policy {
    /// `--no-require-passed`: report the names, enforce nothing.
    pub diagnostic: bool,
    pub sources: Sources,
}

/// `{job, reason: "not_selected"}`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct OutOfScope {
    pub job: String,
    pub reason: &'static str,
}

/// One unmet required instance.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Unmet {
    pub job: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub partition: Option<Partition>,
    pub status: Status,
    pub reason: Reason,
}

/// `requirements`, omitted for normal runs without a floor.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Assessment {
    pub enforced: bool,
    pub complete: bool,
    pub met: Option<bool>,
    pub sources: Sources,
    pub required: Vec<String>,
    pub passed: Vec<String>,
    pub out_of_scope: Vec<OutOfScope>,
    pub unmet: Vec<Unmet>,
}

/// The evaluator's answer: the workflow outcome and the assessment behind it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Verdict {
    pub outcome: &'static str,
    pub requirements: Option<Assessment>,
}

impl Verdict {
    /// Summary `success`: the execution passed.
    pub fn success(&self) -> bool {
        self.outcome == "passed"
    }
}

/// Whether a result is minimal execution evidence: passed, and at least one
/// non-condition command ran (for a call, a passing descendant leaf did).
pub fn evidence(result: &JobResult) -> Result<(), Reason> {
    match result.status {
        Status::Passed if result.executed => Ok(()),
        Status::Passed if result.workflow.is_some() => Err(Reason::CallNoEvidence),
        Status::Passed => Err(Reason::NoCommandExecuted),
        Status::Failed => Err(Reason::Failed),
        Status::TimedOut => Err(Reason::TimedOut),
        Status::Cancelled => Err(Reason::Cancelled),
        Status::Skipped => Err(result
            .skip_reason
            .expect("every skipped result records why")
            .into()),
    }
}

/// The one evaluator. `results` are this invocation's own results,
/// `signalled` the one signal snapshot, `scope` the root's.
pub fn evaluate(results: &[JobResult], signalled: bool, policy: &Policy, scope: Scope) -> Verdict {
    let has = |status: Status| results.iter().any(|r| r.status == status);
    let required = policy.sources.required();
    let requirements = if policy.diagnostic {
        Some(Assessment {
            enforced: false,
            complete: false,
            met: None,
            sources: policy.sources.clone(),
            required,
            passed: Vec::new(),
            out_of_scope: Vec::new(),
            unmet: Vec::new(),
        })
    } else if required.is_empty() {
        None
    } else {
        let mut passed = Vec::new();
        let mut out_of_scope = Vec::new();
        let mut unmet = Vec::new();
        for name in &required {
            let instances: Vec<_> = results.iter().filter(|r| &r.name == name).collect();
            if instances.is_empty() {
                out_of_scope.push(OutOfScope {
                    job: name.clone(),
                    reason: "not_selected",
                });
                continue;
            }
            let before = unmet.len();
            for result in instances {
                if let Err(reason) = evidence(result) {
                    unmet.push(Unmet {
                        job: name.clone(),
                        partition: result.partition,
                        status: result.status,
                        reason,
                    });
                }
            }
            if unmet.len() == before {
                passed.push(name.clone());
            }
        }
        Some(Assessment {
            enforced: true,
            complete: scope == Scope::Full && out_of_scope.is_empty(),
            met: Some(unmet.is_empty()),
            sources: policy.sources.clone(),
            required,
            passed,
            out_of_scope,
            unmet,
        })
    };
    let unmet = requirements
        .as_ref()
        .is_some_and(|a| a.enforced && !a.unmet.is_empty());
    let outcome = if has(Status::Failed) || has(Status::TimedOut) {
        "failed"
    } else if has(Status::Cancelled) || signalled {
        "cancelled"
    } else if unmet {
        "failed"
    } else {
        "passed"
    };
    Verdict {
        outcome,
        requirements,
    }
}

/// Whether any non-condition command ran in these results, including
/// through calls: a calling job's `executed`. For a passed child this is the
/// same as a passing descendant leaf, since a passed child has no failures.
pub fn any_executed(results: &[JobResult]) -> bool {
    results.iter().any(|r| r.executed)
}

/// The caller's enforcement choices for the whole run, resolved before any
/// job starts. Children inherit everything except `cli` names.
#[derive(Clone, Debug, Default)]
pub struct Context {
    /// `--no-require-passed`.
    pub diagnostic: bool,
    /// `run --failed`.
    pub retry: bool,
    /// `--jobs` (or a retry's selection).
    pub selected: bool,
    pub config_mode: ConfigMode,
    pub layers: Layers,
    /// The root's CLI names: new `--require-passed` plus, on a retry, the
    /// inherited ones, in first-seen order.
    pub cli: Vec<String>,
    /// `--require-complete`.
    pub require_complete: bool,
    /// `--require-reporting`.
    pub require_reporting: bool,
}

impl Context {
    pub fn scope(&self) -> Scope {
        Scope::of(self.diagnostic, self.retry, self.selected)
    }

    pub fn execution(&self, root_run_id: &str) -> Execution {
        Execution {
            scope: self.scope(),
            root_run_id: root_run_id.to_owned(),
            config_mode: self.config_mode,
            config_layers: self.layers.clone(),
        }
    }

    /// The policy of an invocation whose workflow configures `config`; only
    /// the root (`root`) adds the CLI names.
    pub fn policy(&self, config: &[String], root: bool) -> Policy {
        Policy {
            diagnostic: self.diagnostic,
            sources: Sources {
                config: config.to_vec(),
                cli: if root { self.cli.clone() } else { Vec::new() },
            },
        }
    }
}

/// How one invocation's run record reached the server.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Delivery {
    /// No run record upload is configured.
    Disabled,
    Acknowledged,
    Pending,
    Rejected,
    Error,
}

impl Delivery {
    /// The tree's delivery: the worst of the root's and every child's.
    pub fn combine(self, other: Self) -> Self {
        fn rank(d: Delivery) -> u8 {
            match d {
                Delivery::Disabled => 0,
                Delivery::Acknowledged => 1,
                Delivery::Pending => 2,
                Delivery::Error => 3,
                Delivery::Rejected => 4,
            }
        }
        if rank(other) > rank(self) {
            other
        } else {
            self
        }
    }
}

/// `--require-reporting`'s prerequisites, checked before execution without
/// reading any value beyond whether it is set: a `[reporting]` block with
/// `history = true`, a project, and both credential variables nonempty.
pub fn reporting_ready(
    reporting: Option<&crate::config::Reporting>,
    lookup: &dyn Fn(&str) -> Option<String>,
) -> anyhow::Result<()> {
    let missing = |what: String| -> anyhow::Result<()> {
        Err(crate::config::ConfigError::new(
            "reporting_unavailable",
            format!("--require-reporting: {what}"),
        )
        .into())
    };
    let Some(reporting) = reporting else {
        return missing("the config has no [reporting] block".into());
    };
    if !reporting.history {
        return missing("[reporting] history is not enabled, so no run record is uploaded".into());
    }
    if reporting.project().is_none() {
        return missing("[reporting] has no project".into());
    }
    for name in [&reporting.url_env, &reporting.token_env] {
        if lookup(name).is_none_or(|value| value.is_empty()) {
            return missing(format!("{name} is not set"));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn result(name: &str, status: Status) -> JobResult {
        JobResult::fixture(name, status)
    }

    fn policy(config: &[&str], cli: &[&str]) -> Policy {
        Policy {
            diagnostic: false,
            sources: Sources {
                config: config.iter().map(|s| s.to_string()).collect(),
                cli: cli.iter().map(|s| s.to_string()).collect(),
            },
        }
    }

    fn unmet(verdict: &Verdict) -> Vec<(String, Option<u32>, Reason)> {
        let assessment = verdict.requirements.as_ref().unwrap();
        assessment
            .unmet
            .iter()
            .map(|u| (u.job.clone(), u.partition.map(|p| p.index), u.reason))
            .collect()
    }

    #[test]
    fn the_required_names_are_the_first_seen_union_config_first() {
        let sources = policy(&["b", "a"], &["a", "c", "b", "d"]).sources;
        assert_eq!(sources.required(), ["b", "a", "c", "d"]);
    }

    #[test]
    fn a_required_skip_fails_with_its_typed_reason_and_an_optional_skip_passes() {
        let mut dependency = result("test", Status::Skipped);
        dependency.skip_reason = Some(SkipReason::Dependency);
        let results = [result("lint", Status::Passed), dependency];
        let required = evaluate(
            &results,
            false,
            &policy(&["lint", "test"], &[]),
            Scope::Full,
        );
        assert_eq!(required.outcome, "failed");
        assert_eq!(
            unmet(&required),
            [("test".into(), None, Reason::SkippedDependency)]
        );
        let assessment = required.requirements.unwrap();
        assert_eq!(assessment.passed, ["lint"]);
        assert_eq!((assessment.complete, assessment.met), (true, Some(false)));

        let optional = evaluate(&results, false, &policy(&["lint"], &[]), Scope::Full);
        assert_eq!(optional.outcome, "passed");
        assert_eq!(optional.requirements.unwrap().met, Some(true));
    }

    #[test]
    fn failure_then_cancellation_then_an_unmet_floor_decide_the_outcome() {
        let skipped = result("test", Status::Skipped);
        let floor = policy(&["test"], &[]);
        // A failure anywhere wins, even over a signal.
        let failed = [result("other", Status::Failed), skipped.clone()];
        assert_eq!(
            evaluate(&failed, true, &floor, Scope::Full).outcome,
            "failed"
        );
        // A signal or a cancelled result without a failure cancels, even
        // with an unmet floor.
        assert_eq!(
            evaluate(std::slice::from_ref(&skipped), true, &floor, Scope::Full).outcome,
            "cancelled"
        );
        let cancelled = [result("other", Status::Cancelled), skipped.clone()];
        assert_eq!(
            evaluate(&cancelled, false, &floor, Scope::Full).outcome,
            "cancelled"
        );
        // Otherwise the unmet floor fails a run with no failed job.
        assert_eq!(
            evaluate(&[skipped], false, &floor, Scope::Full).outcome,
            "failed"
        );
    }

    #[test]
    fn a_pass_without_execution_is_not_evidence() {
        let mut steps = result("lint", Status::Passed);
        steps.executed = false;
        let mut call = result("checks", Status::Passed);
        call.executed = false;
        call.workflow = Some("suite".into());
        let mut ran_call = result("suite-call", Status::Passed);
        ran_call.workflow = Some("suite".into());
        let results = [steps, call, ran_call];
        let verdict = evaluate(
            &results,
            false,
            &policy(&["lint", "checks", "suite-call"], &[]),
            Scope::Full,
        );
        assert_eq!(verdict.outcome, "failed");
        assert_eq!(
            unmet(&verdict),
            [
                ("lint".into(), None, Reason::NoCommandExecuted),
                ("checks".into(), None, Reason::CallNoEvidence),
            ]
        );
        assert_eq!(verdict.requirements.unwrap().passed, ["suite-call"]);
    }

    #[test]
    fn every_partition_must_pass_and_each_unmet_one_is_named() {
        let partition = |index, status| {
            let mut r = result("test", status);
            r.partition = Some(Partition { index, count: 3 });
            r
        };
        let mut third = partition(3, Status::Skipped);
        third.skip_reason = Some(SkipReason::FailFast);
        let results = [
            partition(1, Status::Passed),
            partition(2, Status::Failed),
            third,
        ];
        let verdict = evaluate(&results, false, &policy(&["test"], &[]), Scope::Full);
        assert_eq!(
            unmet(&verdict),
            [
                ("test".into(), Some(2), Reason::Failed),
                ("test".into(), Some(3), Reason::SkippedFailFast),
            ]
        );
        assert!(verdict.requirements.unwrap().passed.is_empty());
    }

    #[test]
    fn unselected_names_are_out_of_scope_and_only_a_full_run_is_complete() {
        let results = [result("lint", Status::Passed)];
        let floor = policy(&["lint", "test"], &[]);
        let selected = evaluate(&results, false, &floor, Scope::Selected);
        assert_eq!(selected.outcome, "passed");
        let assessment = selected.requirements.unwrap();
        assert_eq!(
            (assessment.complete, assessment.met, assessment.passed),
            (false, Some(true), vec!["lint".to_owned()])
        );
        assert_eq!(
            assessment.out_of_scope,
            [OutOfScope {
                job: "test".into(),
                reason: "not_selected"
            }]
        );
        // Complete means accounted for, not passed: a full failure is complete.
        let failed = [
            result("lint", Status::Failed),
            result("test", Status::Passed),
        ];
        let full = evaluate(&failed, false, &floor, Scope::Full)
            .requirements
            .unwrap();
        assert_eq!((full.complete, full.met), (true, Some(false)));
        // A retry is partial even when everything is in scope.
        let retry = evaluate(&failed, false, &floor, Scope::Retry)
            .requirements
            .unwrap();
        assert!(!retry.complete);
    }

    #[test]
    fn a_diagnostic_run_reports_its_names_and_enforces_nothing() {
        let results = [result("test", Status::Skipped)];
        let mut floor = policy(&["test"], &["lint"]);
        floor.diagnostic = true;
        let verdict = evaluate(&results, false, &floor, Scope::Diagnostic);
        assert_eq!(verdict.outcome, "passed");
        let assessment = verdict.requirements.unwrap();
        assert!(!assessment.enforced && !assessment.complete);
        assert_eq!(assessment.met, None);
        assert_eq!(assessment.required, ["test", "lint"]);
        assert!(assessment.passed.is_empty() && assessment.unmet.is_empty());
        assert!(assessment.out_of_scope.is_empty());
        // A diagnostic without a floor still says so.
        let mut empty = policy(&[], &[]);
        empty.diagnostic = true;
        assert!(evaluate(&results, false, &empty, Scope::Diagnostic)
            .requirements
            .is_some());
    }

    #[test]
    fn a_run_without_a_floor_has_no_assessment() {
        let results = [result("test", Status::Skipped)];
        let verdict = evaluate(&results, false, &policy(&[], &[]), Scope::Full);
        assert_eq!((verdict.outcome, verdict.requirements), ("passed", None));
    }

    #[test]
    fn delivery_combines_to_the_worst_state() {
        use Delivery::*;
        assert_eq!(Disabled.combine(Acknowledged), Acknowledged);
        assert_eq!(Acknowledged.combine(Pending), Pending);
        assert_eq!(Error.combine(Acknowledged), Error);
        assert_eq!(Pending.combine(Rejected), Rejected);
    }
}
