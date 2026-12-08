//! Redacting log writer (AGENTS.md §11).
//!
//! No log line may contain a Bearer key, a hash/pepper value or URL userinfo.
//! Redaction happens at the writer, so a forgotten `info!("{key}")` is still
//! safe.

use std::io::{self, Write};

use tracing_subscriber::fmt::MakeWriter;

/// Redact known secret shapes in one text line.
pub fn redact(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    let mut index = 0;
    while index < chars.len() {
        if starts_with(&chars, index, "planner_") {
            index += "planner_".len();
            while index < chars.len()
                && (chars[index].is_ascii_alphanumeric() || chars[index] == '_')
            {
                index += 1;
            }
            out.push_str("planner_<redacted>");
            continue;
        }
        let secret_name = ["sha256=", "pepper="]
            .into_iter()
            .find(|name| starts_with(&chars, index, name));
        if let Some(name) = secret_name {
            index += name.len();
            while index < chars.len()
                && (chars[index].is_ascii_alphanumeric()
                    || matches!(chars[index], '=' | '+' | '/' | '_' | '-'))
            {
                index += 1;
            }
            out.push_str(name);
            out.push_str("<redacted>");
            continue;
        }
        if starts_with(&chars, index, "https://") || starts_with(&chars, index, "http://") {
            let start = index;
            while index < chars.len() && !chars[index].is_whitespace() {
                index += 1;
            }
            let token: String = chars[start..index].iter().collect();
            if let Some(scheme_end) = token.find("://") {
                let authority = &token[scheme_end + 3..];
                if let Some(at) = authority.find('@') {
                    let path = authority.find('/').unwrap_or(authority.len());
                    if at < path {
                        out.push_str(&token[..scheme_end + 3]);
                        out.push_str("<redacted>@");
                        out.push_str(&authority[at + 1..]);
                        continue;
                    }
                }
            }
            out.push_str(&token);
            continue;
        }
        out.push(chars[index]);
        index += 1;
    }
    out
}

/// Install the global subscriber with the configured filter.
///
/// # Panics
///
/// Only if a subscriber was already set; `main` calls this exactly once.
pub fn init(filter: &str) {
    let subscriber = tracing_subscriber::fmt()
        .with_writer(RedactingWriter)
        .with_env_filter(tracing_subscriber::EnvFilter::new(filter))
        .with_target(false)
        .finish();
    tracing::subscriber::set_global_default(subscriber)
        .expect("install the tracing subscriber exactly once at startup");
}

fn starts_with(chars: &[char], index: usize, prefix: &str) -> bool {
    prefix
        .chars()
        .enumerate()
        .all(|(offset, expected)| chars.get(index + offset) == Some(&expected))
}

#[derive(Debug)]
struct RedactingWriter;

impl<'a> MakeWriter<'a> for RedactingWriter {
    type Writer = RedactedLine;

    fn make_writer(&'a self) -> Self::Writer {
        RedactedLine(String::new())
    }
}

#[derive(Debug)]
struct RedactedLine(String);

impl io::Write for RedactedLine {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.0.push_str(&String::from_utf8_lossy(bytes));
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        if !self.0.is_empty() {
            eprintln!("{}", redact(&self.0));
            self.0.clear();
        }
        Ok(())
    }
}

impl Drop for RedactedLine {
    fn drop(&mut self) {
        let _ = self.flush();
    }
}
