//! The acceptance rule against real `cp_verify` output: FlashProve's full-size example proof
//! (1,001 tokens, r=23 e=1024), verified in WSL Ubuntu 24.04 by step0/wsl/capture_yes.sh.

use fp_agent::verifier::accept_output;

const YES: &str = include_str!("fixtures/fullsize_yes.txt");

#[test]
fn accepts_real_yes() {
    assert!(accept_output(true, YES, 23, 1024));
}

#[test]
fn rejects_wrong_range_or_exit() {
    assert!(!accept_output(true, YES, 22, 1024), "r must match the job's prompt");
    assert!(!accept_output(true, YES, 23, 1023), "e must match the job's reply");
    assert!(!accept_output(false, YES, 23, 1024), "nonzero exit is never a pass");
}

#[test]
fn rejects_truncated_or_altered_output() {
    let no_last = YES.trim_end().strip_suffix("YES").unwrap();
    assert!(!accept_output(true, no_last, 23, 1024));
    let other_policy = YES.replace("policy=exact-match", "policy=top-k");
    assert!(!accept_output(true, &other_policy, 23, 1024));
    let no_pow = YES.replace("proof of work: up to 32 bits", "proof of work: none");
    assert!(!accept_output(true, &no_pow, 23, 1024));
}

/// A real trading decision proved on the GPU box in Phase B (prompt 158 tokens, answer "40" + <|eot|>,
/// r=157 e=159), verified on the PC exactly as fp-agent runs cp_verify (stdout, y = 4 zero bytes).
const DECISION_YES: &str = include_str!("fixtures/decision_yes.txt");

#[test]
fn accepts_real_decision_proof() {
    assert!(accept_output(true, DECISION_YES, 157, 159));
    assert!(!accept_output(true, DECISION_YES, 157, 160));
}
