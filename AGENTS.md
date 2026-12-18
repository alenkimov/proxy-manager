# Agent Guidelines

## Code Style & Comments
- **Comments (default to none):** Add a comment only when code cannot express a non-obvious **why** (external API quirks, concurrency/ordering/safety invariants, subtle domain constraints, intentional workarounds/trade-offs) or a concise non-trivial public contract.
- **No noise or ephemeral refs:** Never write what-narration, commented-out dead code, diff/history chatter (`"as before"`, `"changed from X"`), or links to temporary plans, tickets, or PRs; state the invariant directly in code instead.
- **Zero stale comments:** Whenever you edit code, update or delete every nearby comment whose claim changed — a misleading comment is worse than no comment.

## Project Invariants
- **Vault boundary:** Never return plaintext proxy passwords, rotation URLs, or provider API keys in `GET` endpoints, UI responses, or logs. Encrypt secrets at rest via `SecretVault` (AES-256-GCM).
- **SQLite migrations:** Never edit an already-shipped migration file (`crates/pm-core/migrations/0001_*.sql`, etc.) — always add a new numbered migration.
- **Data Plane latency:** Keep `pm-dataplane` strictly lock-free (`ArcSwap<RoutingSnapshot>`), L4 TCP passthrough without TLS termination, and isolated from Control Plane DB/HTTP work.
- **License & public repo hygiene:** Keep all dependencies MIT/Apache-2.0/BSD/ISC/Unlicense compatible (no GPL/AGPL) and never commit private client project names, credentials, or local machine paths.
