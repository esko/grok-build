# CROC-021 verification record

Status: accepted locally; integrated on `croc/integration` at `40c39f4`

## Exact commands

```sh
cargo test -p xai-grok-config --lib croc_job_store -- --nocapture
cargo test -p xai-grok-config --lib
rustfmt --edition 2024 --check crates/codegen/xai-grok-config/src/croc_job_store.rs
git diff --check
```

## Results

- `cargo test -p xai-grok-config --lib croc_job_store`: **16 passed, 0 failed**, 183 filtered out.
- `cargo test -p xai-grok-config --lib`, run after rebasing onto the integrated CROC-020 commit
  `73487eb`: **214 passed, 0 failed**. This is the first execution of the combined
  CROC-020 + CROC-021 configuration crate; neither candidate had been compiled against the other
  before this run.
- `rustfmt --edition 2024 --check` on the new module: exit 0, no output.
- `git diff --check`: exit 0, no output.

`cargo fmt --all -- --check` was deliberately **not** used. On this host it formats roughly 250
workspace files, drove load average above 19 with swap at 96%, and made the container unusable for
the other writers. Formatting was verified directly on the one file this issue adds, which is the
same guarantee at a fraction of the cost.

## Evidence per acceptance criterion

- Replay equivalence and byte-identical materialization: `..._replay_matches_load_and_state_file_is_byte_identical`.
- Log is authoritative: `..._deleting_job_json_regenerates_it_identically`.
- Dense sequence: `..._hand_edited_sequence_gap_is_rejected`.
- Torn tail, all three donor cases from `xai-workflow`'s journal:
  `..._torn_tail_is_recovered_and_next_append_lands_at_correct_sequence`,
  `..._complete_unterminated_final_line_is_kept_and_terminated`,
  `..._whitespace_only_unterminated_tail_is_truncated_away`.
- Corruption is not silently dropped: `..._terminated_malformed_line_mid_file_is_a_hard_error`.
- Duplicate request across a reopened store: `..._duplicate_idempotency_key_on_reopened_store_is_already_applied`.
- Owner epoch: `..._stale_owner_epoch_is_rejected_then_acquire_bumps_it`.
- Forward reader: `..._unknown_field_survives_replay_unknown_type_and_version_are_rejected`.
- Lifecycle: `..._invalid_transitions_from_terminal_and_nonterminal_are_rejected`.
- Fail-closed inputs: `..._credential_shaped_payload_key_is_rejected_and_nothing_written`,
  `..._symlinked_events_file_and_job_dir_are_rejected`.
- Canonical paths: `..._data_dir_with_spaces_works_end_to_end`.
- Bounded, observable retry: `..._bounded_lock_timeout_leaves_no_partial_state`.
- Determinism: `..._clock_injection_is_deterministic`.

## Environment classification

Unlike CROC-020, this issue records **no** infrastructure limitation. Its mutable scope is the
`xai-grok-config` crate, which compiles and tests cleanly on this Alpine/musl host. The unchanged
upstream `sqlite-vec 0.1.7-alpha.2` failure only affects targets that pull the full
`xai-grok-shell` dependency graph, and CROC-021 deliberately does not.

No test or code path makes a provider call or an application network request. `cargo` fetched
locked dependencies from the registry while regenerating `Cargo.lock` during the rebase.

## Integration note

The first integration attempt was a direct cherry-pick into the shared checkout while another
writer had verification running there; that writer correctly aborted it. The accepted approach
rebased `croc/issue/CROC-021` onto `73487eb` inside its own worktree, resolved the three predicted
CROC-020 collisions (`Cargo.lock`, `xai-grok-config/Cargo.toml`, `lib.rs`) by union plus one
deduplicated `dirs` entry, re-ran the full crate suite, and only then fast-forwarded the
integration branch. Integration work must not leave a conflict window open in a shared checkout.

## Known limitations

- `crates/codegen/xai-grok-shell/src/croc/mod.rs` does not re-export the job store. That file was
  owned by the CROC-020 candidate while CROC-021 was in flight. The one-line re-export belongs to
  the first consumer that needs it from the shell, which is CROC-022.
- `job.json` is rewritten on every append. The intent records this as an open product question; a
  checkpoint policy requires measured evidence and belongs to storage hardening.
- Two Croc path types now exist: `CrocPaths` (CROC-020, configuration root) and `CrocJobPaths`
  (CROC-021, data root). They address different XDG roots and are correct as written, but a later
  issue should unify their construction.
