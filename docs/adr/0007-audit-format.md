# ADR-0007: Redacted append-only JSONL audit

- Status: locked
- Date: 2026-12-08

## Context

Every tool call needs an auditable trace without turning the log into a second
copy of untrusted task text or a secret store. A failed audit write must not be
silently ignored: the audit record is part of the trust boundary.

## Decision

`PLANNER_AUDIT_FILE` (default `./data/audit.jsonl`) holds one JSON object per
line with exactly five fields: `label`, `tool`, `outcome`, `status`,
`duration_ms`. `audit::AuditWriter` creates parent directories, opens with
mode `0600`, refuses an existing group/world-readable file, appends a single
newline-terminated record, and returns every I/O or serialization error to
the caller. Labels, tool names and outcome tokens are validated (non-empty,
no control characters; labels must not look like `planner_…` keys). Task
description/reason free text and credential values are never recorded.

## Consequences

- Decision #13 is locked; the G0 implementation already matches this format.
- G2 tools call `AuditWriter::append` before returning a result; a failure
  fails the tool call.
- Redaction is structural — fields that could carry secrets are absent — and
  is backed by the G3 secret-leak tests rather than by scrubbing after the
  fact.
