//! Pure task model re-exported from `planner-client` (ADR-0001).
//!
//! These types contain no I/O, runtime, network or key material: statuses,
//! the transition graph, ETags, task drafts and validation come from the
//! library's `model` module and remain unit-testable without I/O.

pub use planner_client::model::*;
// The ETag lives at the library root but is pure data, so it belongs here too.
pub use planner_client::ETag;
