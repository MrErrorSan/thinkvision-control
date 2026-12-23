//! The single-instance channel's wire format. A later launch sends its arguments as one line of JSON (an array of
//! strings); the running copy answers one line, `{"exit":N,"stdout":"…","stderr":"…"}`. A line is shorter than
//! [`MAX_LINE`] bytes, newline included.

use serde::{Deserialize, Serialize};

pub const MAX_LINE: usize = 64 * 1024;

/// A reply's `exit` when the running copy can't take the verb now: a command-line run (its own or another launch's)
/// is still going, or it is closing. The launch tries again. Never a process exit code.
pub const EXIT_BUSY: i32 = 75;

/// What a forwarded launch gets back: its exit code and what it would have printed.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Reply {
    pub exit: i32,
    pub stdout: String,
    pub stderr: String,
}

impl Reply {
    pub fn busy() -> Self {
        Self { exit: EXIT_BUSY, ..Self::default() }
    }

    pub fn is_busy(&self) -> bool {
        self.exit == EXIT_BUSY
    }
}

pub fn encode_request<S: AsRef<str>>(args: &[S]) -> String {
    let args: Vec<&str> = args.iter().map(AsRef::as_ref).collect();
    serde_json::to_string(&args).unwrap_or_else(|_| "[]".into())
}

/// None when `line` isn't a JSON array of strings.
pub fn decode_request(line: &str) -> Option<Vec<String>> {
    serde_json::from_str(line.trim()).ok()
}

/// Halves the longer output until the line fits in [`MAX_LINE`].
pub fn encode_reply(reply: &Reply) -> String {
    let mut reply = reply.clone();
    loop {
        let line = serde_json::to_string(&reply).unwrap_or_default();
        if line.len() < MAX_LINE {
            return line;
        }
        let longer = if reply.stdout.len() >= reply.stderr.len() { &mut reply.stdout } else { &mut reply.stderr };
        let mut half = longer.len() / 2;
        while !longer.is_char_boundary(half) {
            half -= 1;
        }
        longer.truncate(half);
    }
}

pub fn decode_reply(line: &str) -> Option<Reply> {
    serde_json::from_str(line.trim()).ok()
}
