# BOHCA 0.4.3 — Amazon entitlement correctness closure

Patch milestone on the 0.4 development line. Schema stays at **7**; no data
migration is introduced because no persisted data shape changes. Existing
libraries upgrade implicitly (the version marker already covers the account
scopes introduced in 0.4.2).

## Amazon entitlement-state validation

`AmazonCollector::page` previously treated a row as a positive entitlement
unless its `state` field was present *and* different from `"LIVE"`:

```rust
row.get("state").and_then(Value::as_str).is_some_and(|s| s != "LIVE")
```

A row with no `state`, a `null` state or a non-string state therefore passed
the predicate and could become `owned: true`. That is a fabrication risk.

Ownership is now derived from a single strict predicate, `amazon_entitlement_state`:

- `"LIVE"` → positive entitlement.
- Known non-live tombstones (`CANCELLED`, `CANCELED`, `EXPIRED`, `REVOKED`,
  `PENDING`, `PENDING_ACTIVATION`, `NOT_ENTITLED`) → skipped, never ownership.
- Missing, `null`, or non-string `state` → rejected as invalid provider data.
- Any other unknown string state → rejected conservatively.

Because a validation failure aborts the whole staged snapshot, the transaction
never commits, and the previously stored Amazon ownership observations remain
intact. Historical ownership is never revoked by a malformed or failed response,
and a later successful sync re-establishes provider truth. Cached historical
Amazon observations (`Amazon` local cache import) remain a separate code path
and are unaffected.

## Regression coverage

New focused tests in `crates/bohca-connectors/src/native_accounts/inventory.rs`:

- `amazon_requires_explicit_live_state_and_never_fabricates_ownership` — `LIVE`
  accepted; known non-live states skipped; missing / `null` / numeric / object /
  padded / unknown state rejected; structurally valid empty page accepted with
  zero games.
- `amazon_invalid_or_conflicting_rows_abort_before_any_commit_and_preserve_history`
  — a partially invalid page rejects as a whole; conflicting duplicate product
  IDs across pages reject; an empty but structurally valid Amazon result is not
  treated as an empty library, so `make_inventory` retains the previous library.
- `cancellation_stops_waiting_provider_requests_during_pagination` in
  `native_accounts.rs` — the request gate honours the cancellation flag mid-flight.
- The pre-existing fixture that passed without any `state` field was corrected to
  supply `"state":"LIVE"`.

## Verification

- `cargo test -p bohca-connectors` — 30 library tests plus the account/Amazon
  integration targets pass.
- `cargo clippy -p bohca-connectors --all-targets -- -D warnings` passes.
- `cargo fmt --all -- --check` passes.

No account reconnection is required to pick up this fix; the next Amazon live
sync exercises the corrected predicate.

## Remaining known limits

- Live Amazon acceptance of the corrected predicate still depends on the user
  performing a live sync; the fix is validated by fixture tests, not by a live
  provider call in this repository.
- Broader regional/MFA authentication, Xbox full-catalog coverage, HowLongToBeat,
  the redesigned game page and Playnite migration are subsequent 0.5.0 work.
