# DSH validation record

Recorded 2026-12-09 (+08:00), branch `feat/dsh-output-compression`, based on `15bbde24ccd73d2c823edafad5037915133fed47`. The tested working tree was subsequently committed as `10584d0` (Copilot test race fix) and `06da33f` (14 DSH integration files, 975 insertions, 4 deletions). The coordinating agent reviewed this record against the final logs before committing it.

## Latest completed gate

**Passed with split permission coverage.** A single unrestricted full-suite invocation is not claimed: normal root bypasses `0555` directories, while removing DAC capabilities breaks an existing root-specific ownership/mode test.

Cargo test and Clippy gate commands used Rust `+1.91.0`, `--locked`, and these resource limits:

```sh
CARGO_BUILD_JOBS=1 CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0 \
  prlimit --cpu=900 --as=3221225472 -- <command>
```

The completed test commands were:

```sh
cargo +1.91.0 test --locked --all -- \
  --skip opencode_plugin_survives_read_only_claude_dir \
  --skip claude_setup_survives_opencode_install_failure

setpriv --bounding-set=-dac_override,-dac_read_search \
  cargo +1.91.0 test --locked --test init_opencode_test
```

- [Full-suite log](/root/rtk/dsh-cargo-test.log): completed through workspace doctests; RTK unit tests **5,123 passed, 0 failed, 8 ignored**; DSH CLI integration tests **4 passed**; Copilot repository-hook tests **2 passed**. OpenCode tests were **9 passed, 2 filtered out** in this invocation.
- [Permission-test log](/root/rtk/dsh-permission-test.log): the entire OpenCode integration target passed with DAC capabilities removed: **11 passed, 0 failed, none filtered out**, including both cases skipped above. The main run passed 6,083 tests; adding the two separately covered cases yields **6,085 unique passing tests, 8 ignored, 0 failed**. The permission-only run used the same limits except `--cpu=120`.
- [Clippy log](/root/rtk/dsh-clippy.log): `cargo +1.91.0 clippy --locked --all-targets -- -D warnings` completed successfully.
- The coordinating gate reported exit status **0**, including root and proxy formatting checks (`cargo +1.91.0 fmt --all -- --check` and `cargo +1.91.0 fmt --manifest-path proxy/Cargo.toml --all -- --check`). Formatting success is from that gate report; the three logs linked above record test/Clippy output.

## Earlier failures and resolution

These rounds precede the latest successful split gate. Logs at the same paths were overwritten; preserve this history when interpreting current results.

1. An earlier run passed **5,123 unit tests**, then encountered a Copilot-hook stdin `BrokenPipe`: the missing-RTK hook can exit before reading stdin. The test helper in [the Copilot test](/root/rtk/upstream/tests/copilot_repo_hook_test.rs) now tolerates **only** `ErrorKind::BrokenPipe`; it still waits for the process and retains all existing exit-status, stdout, stderr, JSON and rewrite assertions. Other write errors still fail.
2. A subsequent normal-root run failed permission-dependent cases in [the OpenCode test](/root/rtk/upstream/tests/init_opencode_test.rs), because root can bypass a `0555` directory. No production or OpenCode-test workaround was introduced.
3. A full `setpriv --bounding-set=-dac_override,-dac_read_search cargo +1.91.0 test --locked --all` attempt then failed the existing `hooks::init::tests::test_atomic_write_as_root_gives_the_file_back_to_its_owner` test at [the root ownership assertion](/root/rtk/upstream/src/hooks/init/mod.rs#L3335): `assertion left == right failed`, `left: 384`, `right: 416`. Its final result was **5,122 passed, 1 failed, 8 ignored**. The latest gate therefore keeps normal capabilities for the main suite and restricts them only for the OpenCode integration target.

## Adapter and live DSH checks

The following checks were reported by the coordinating session; they were not rerun while writing this record:

- `node --check hooks/dsh/index.js` succeeded; `node --test hooks/dsh/test.mjs` passed **7 tests**. Coverage includes command eligibility, stdout-only replacement, session sandbox policy, result metadata preservation, cancellation, failures and pytest summary safeguards.
- The DSH bundle was installed and applied in the live profile. A real `bash` invocation of `git diff` reduced stdout from **8,888 to 7,401 bytes (16.7%)**. This measures output bytes, not API billing or token counts.
- Installed binary: [/usr/local/bin/rtk](/usr/local/bin/rtk), version **0.49.0**.
- Locale and resource exports were validated. **Browser rendering was not verified.**

Scope of this recording task: inspect Git state and existing evidence, then add this file only; no builds, commits or pushes were performed by the recorder.
