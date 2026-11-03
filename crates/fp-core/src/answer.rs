//! Parsing the model's reply into an action.
//!
//! Exact match forbids constrained decoding (masking changes the argmax, so the proof would fail).
//! The model is asked for its answer in the prompt, and the program accepts only replies that are
//! exactly one of a short list of allowed token sequences followed by an end token. Anything else
//! is `Hold`.

use crate::request::check_reply_end;

pub const MAX_ANSWER_TOKENS: usize = 4;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Hold,
    /// Target SOL weight, in whole percent (0..=100).
    TargetSolPct(u8),
}

/// An allowed answer: `tokens[..len]`, then an end token.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct AnswerSpec {
    pub tokens: [u32; MAX_ANSWER_TOKENS],
    pub len: u8,
    pub target_sol_pct: u8,
}

pub fn parse_reply(reply: &[u32], end_tokens: &[u32], answers: &[AnswerSpec]) -> Action {
    if check_reply_end(reply, end_tokens).is_err() {
        return Action::Hold;
    }
    let body = &reply[..reply.len() - 1];
    answers
        .iter()
        .find(|a| a.len as usize == body.len() && a.len > 0 && &a.tokens[..a.len as usize] == body)
        .map(|a| Action::TargetSolPct(a.target_sol_pct.min(100)))
        .unwrap_or(Action::Hold)
}

#[cfg(test)]
mod tests {
    use super::*;
    const EOT: u32 = 7;

    fn answers() -> [AnswerSpec; 2] {
        [
            AnswerSpec { tokens: [40, 0, 0, 0], len: 1, target_sol_pct: 40 },
            AnswerSpec { tokens: [61, 62, 0, 0], len: 2, target_sol_pct: 100 },
        ]
    }

    #[test]
    fn parses_known_answers() {
        assert_eq!(parse_reply(&[40, EOT], &[EOT], &answers()), Action::TargetSolPct(40));
        assert_eq!(parse_reply(&[61, 62, EOT], &[EOT], &answers()), Action::TargetSolPct(100));
    }

    #[test]
    fn anything_else_holds() {
        assert_eq!(parse_reply(&[40], &[EOT], &answers()), Action::Hold); // no end token
        assert_eq!(parse_reply(&[40, 1, EOT], &[EOT], &answers()), Action::Hold);
        assert_eq!(parse_reply(&[61, EOT], &[EOT], &answers()), Action::Hold);
        assert_eq!(parse_reply(&[EOT], &[EOT], &answers()), Action::Hold);
    }
}
