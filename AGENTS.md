# Agent Guidelines

## Code Style & Comments
- **Deep modules & Production SLOC (`R-047`):** Soft target `<= 800`, hard cap `<= 1,200` **production SLOC** per file across `crates/**/*.rs` and `ui/src/**/*.{ts,tsx}` (excluding blanks, comments, generated schemas, inline Rust `#[cfg(test)]` blocks, and verified pure `// strict: static-catalog` files), plus `<= 150` prod SLOC per function. Split only along real domain boundaries — never create single-consumer `*_helpers`/`*_part2` shards or evict inline Rust tests (`scripts/check-sloc.mjs`, `scripts/sloc-baseline.json`).
- **Comments (default to none):** Add a comment only when code cannot express a non-obvious **why** (external API quirks, concurrency/ordering/safety invariants, subtle domain constraints, intentional workarounds/trade-offs) or a concise non-trivial public contract.
- **No noise or ephemeral refs:** Never write what-narration, commented-out dead code, diff/history chatter (`"as before"`, `"changed from X"`), or links to temporary plans, tickets, or PRs; state the invariant directly in code instead.
- **Zero stale comments:** Whenever you edit code, update or delete every nearby comment whose claim changed — a misleading comment is worse than no comment.

## Project Invariants
- **Vault boundary:** Never return plaintext proxy passwords, rotation URLs, or provider API keys in `GET` endpoints, UI responses, or logs. Encrypt secrets at rest via `SecretVault` (AES-256-GCM).
- **SQLite migrations:** Never edit an already-shipped migration file (`crates/pm-core/migrations/0001_*.sql`, etc.) — always add a new numbered migration.
- **Data Plane latency:** Keep `pm-dataplane` strictly lock-free (`ArcSwap<RoutingSnapshot>`), L4 TCP passthrough without TLS termination, and isolated from Control Plane DB/HTTP work.
- **License & public repo hygiene:** Keep all dependencies MIT/Apache-2.0/BSD/ISC/Unlicense compatible (no GPL/AGPL) and never commit private client project names, credentials, or local machine paths.
