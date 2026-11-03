//! FlashProve request files.
//!
//! `cp_verify` takes a request file of `WINDOW` little-endian u32 token ids followed by `r` and `e`
//! (no nonce: the nonce only exists in the serving layer's spool). For a prompt of P tokens and a
//! whole reply of R tokens (end token included): tokens = prompt ‖ reply ‖ fill, r = P-1, e = P+R-1.
//! This mirrors `spool.whole_reply(prompt, reply, 1024, end_token, fill=0)` byte for byte.

use alloc::vec::Vec;

/// Window length T at full size (2^lt with lt = 10 in Maverick's policy.txt).
pub const WINDOW: usize = 1024;
/// Filler token. The shipped tools on both sides pad with 0.
pub const FILL_TOKEN: u32 = 0;
/// Size of a full-size request file: (T + 2) words.
pub const REQUEST_BYTES: usize = (WINDOW + 2) * 4;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RequestError {
    EmptyPrompt,
    EmptyReply,
    TooLong,
    /// Reply does not end with one of the end tokens.
    NoEndToken,
    /// An end token appears before the reply's last token.
    EarlyEndToken,
}

/// True if `t` is one of the model's end tokens. Zeros in `end_tokens` are unused slots.
pub fn is_end_token(t: u32, end_tokens: &[u32]) -> bool {
    end_tokens.iter().any(|&e| e != 0 && e == t)
}

/// Check that a reply ends with exactly one end token, at its end.
pub fn check_reply_end(reply: &[u32], end_tokens: &[u32]) -> Result<(), RequestError> {
    let (last, body) = reply.split_last().ok_or(RequestError::EmptyReply)?;
    if body.iter().any(|&t| is_end_token(t, end_tokens)) {
        return Err(RequestError::EarlyEndToken);
    }
    if !is_end_token(*last, end_tokens) {
        return Err(RequestError::NoEndToken);
    }
    Ok(())
}

/// The checked range (r, e) for a whole reply.
pub fn whole_reply_range(prompt_len: usize, reply_len: usize) -> (u32, u32) {
    ((prompt_len - 1) as u32, (prompt_len + reply_len - 1) as u32)
}

/// Bytes of the request file whose checked range is the whole reply.
/// `end_tokens` must be non-empty: a reply without its end token would verify as a truncated one.
pub fn request_bytes(prompt: &[u32], reply: &[u32], end_tokens: &[u32]) -> Result<Vec<u8>, RequestError> {
    if prompt.is_empty() {
        return Err(RequestError::EmptyPrompt);
    }
    check_reply_end(reply, end_tokens)?;
    if prompt.len() + reply.len() > WINDOW {
        return Err(RequestError::TooLong);
    }
    let (r, e) = whole_reply_range(prompt.len(), reply.len());
    let mut out = Vec::with_capacity(REQUEST_BYTES);
    for &t in prompt.iter().chain(reply.iter()) {
        out.extend_from_slice(&t.to_le_bytes());
    }
    for _ in (prompt.len() + reply.len())..WINDOW {
        out.extend_from_slice(&FILL_TOKEN.to_le_bytes());
    }
    out.extend_from_slice(&r.to_le_bytes());
    out.extend_from_slice(&e.to_le_bytes());
    debug_assert_eq!(out.len(), REQUEST_BYTES);
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    const EOT: u32 = 200_008;

    #[test]
    fn layout_matches_docs_example() {
        // docs/verifying.md: P=10, R=5 → range 9:14.
        let prompt: Vec<u32> = (1..=10).collect();
        let reply = [11, 12, 13, 14, EOT];
        let b = request_bytes(&prompt, &reply, &[EOT]).unwrap();
        assert_eq!(b.len(), 4104);
        let w = |i: usize| u32::from_le_bytes(b[i * 4..i * 4 + 4].try_into().unwrap());
        assert_eq!(w(0), 1);
        assert_eq!(w(14), EOT);
        assert_eq!(w(15), 0);
        assert_eq!(w(1023), 0);
        assert_eq!((w(1024), w(1025)), (9, 14));
    }

    #[test]
    fn rejects_bad_replies() {
        let p = [1u32; 10];
        assert_eq!(request_bytes(&p, &[5, 6], &[EOT]), Err(RequestError::NoEndToken));
        assert_eq!(request_bytes(&p, &[EOT, 6, EOT], &[EOT]), Err(RequestError::EarlyEndToken));
        assert_eq!(request_bytes(&[], &[EOT], &[EOT]), Err(RequestError::EmptyPrompt));
        assert_eq!(request_bytes(&[1; 1024], &[EOT], &[EOT]), Err(RequestError::TooLong));
        assert!(request_bytes(&[1; 1023], &[EOT], &[EOT]).is_ok());
    }

    #[test]
    fn zero_slots_are_not_end_tokens() {
        // Token 0 is the filler; an unused end-token slot of 0 must not match it.
        assert!(!is_end_token(0, &[EOT, 0, 0, 0]));
    }
}
