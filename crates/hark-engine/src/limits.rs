//! Limits on what one rule may use.

/// Limits on what a scan may use. Reaching one makes a rule's result an error, never a
/// silent "no match".
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limits {
    /// The largest decoded body that a rule may read, in bytes.
    pub body_bytes: usize,

    /// The most matches of one pattern in one entry.
    pub matches: usize,

    /// The most steps for one rule on one item. Evaluating an expression is a step, and
    /// so is each kilobyte of text it reads and each 16 bytes it writes. Searching for
    /// patterns is not counted, since each search runs at most once.
    pub steps: u64,

    /// The deepest that loops may nest.
    pub loop_nesting: usize,

    /// The deepest that the JSON in a body or string may nest. Values above
    /// [`MAX_NESTING`](hark_har::json::MAX_NESTING) have no further effect.
    pub json_nesting: usize,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            body_bytes: 32 << 20,
            matches: 100_000,
            steps: 10_000_000,
            loop_nesting: 4,
            json_nesting: 128,
        }
    }
}

/// The limit that stopped a rule.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, thiserror::Error)]
pub enum Limit {
    /// See [`Limits::body_bytes`].
    #[error("a body is larger than the limit")]
    BodyBytes,

    /// See [`Limits::matches`].
    #[error("a pattern has more matches in one entry than the limit")]
    Matches,

    /// See [`Limits::steps`].
    #[error("the rule took more steps than the limit")]
    Steps,

    /// See [`Limits::loop_nesting`].
    #[error("the rule's loops nest more deeply than the limit")]
    LoopNesting,

    /// See [`Limits::json_nesting`].
    #[error("a JSON text nests more deeply than the limit")]
    JsonNesting,
}
