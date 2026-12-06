# 004 — Collaborative CRDT Room Sync

- **Status:** open
- **Headless:** planned
- **Target crates:** `drawcraft-core`, `drawcraft-engine`

## Goal

Add optional element-level last-writer-wins (`version`, `version_nonce`, `updated`) room sync over WebSockets compatible with headless and desktop sessions without violating downward layering.

## Acceptance Criteria

- Deterministic element merge reconciliation grounded in existing `version` and `version_nonce` fields.
- Clean separation in a leaf sync module so offline/local builds require zero network servers.
