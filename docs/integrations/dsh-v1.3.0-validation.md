# DSH v1.3.0 Port Validation

## Scope

- Baseline: official RTK v1.3.0, commit `b3693b49c56ce2bf8d6529600a8a586345a6f226`.
- Validated source: the DSH support changes on top of that baseline, tested in the working tree before committing. This record is included with those changes.
- Original installed RTK v1.3.0 SHA256: `67e765b9ae43580042d89fbbacc9d61946cd8d867582a277670cc3824897e80a`.

## Validation status

- Static review: complete; no concrete compile, runtime, installation-safety, or regression risks identified in the changed Rust files or the new DSH init/test files.
- Formatting and `git diff --check`: passed before the release build.
- Release build: `cargo build --release --locked --bin rtk` completed successfully (job `bash-fbf205c383924513`, exit code 0; optimized release build). Environment included `CARGO_BUILD_JOBS=1`, `CARGO_PROFILE_RELEASE_DEBUG=0`, `CARGO_PROFILE_RELEASE_INCREMENTAL=false`, and `prlimit --cpu=900 --as=3221225472`.
- Built binary: SHA256 `aabf526732c8930a7d0e903b21e910bc2d82776feaafec3c3c7cd1ac5797a54f`; reports RTK 1.3.0.
- DSH JavaScript: `node --check` passed; `node --test hooks/dsh/test.mjs` passed all 7 tests.
- DSH plugin status: `include:rtk-dsh-output` (`@rtk-ai/dsh`) was confirmed enabled with `fiberPhase: active`.
- Isolated release-binary lifecycle checks passed: dry-run made no writes; install/idempotency/show worked; modified `index.js` was rejected on init; uninstall preserved the modified file; after restoring it, init/uninstall cleaned the bundle; global lifecycle worked; `hook check` emitted `POST-EXEC OUTPUT FILTER` and exited 1; no `DSH_HOME` profile writes were observed.
- Filter smoke checks through the release binary passed with exit 0 and no stderr: pytest 531→156 bytes, ctest 681→149 bytes, cargo-test 2691→66 bytes, synthetic git-diff 859→794 bytes.
- Live installed-binary `git diff` check: raw input was 7582 bytes; `rtk pipe --filter git-diff` output was 6439 bytes with zero stderr. Running the actual `git diff` in this worktree produced compressed file headings and change summaries, consistent with the filter.
- Installation: installed at `/usr/local/bin/rtk` after a hash precondition, using atomic `os.replace`. The original binary was backed up at `/root/rtk/backups/rtk-1.3.0-original-67e765b9ae43`; its SHA256 matched the recorded original (`67e765b9ae43580042d89fbbacc9d61946cd8d867582a277670cc3824897e80a`). Installed binary uid/gid remained 1001 and mode remained 0755. Post-install version, hash, and DSH dry-run checks passed.
- At that earlier validation point, Rust `cargo test` and Clippy had not run on this v1.3.0 port. They have since completed as recorded below: both formatting checks and Clippy passed in r2; the r3 test commands passed with the permission-sensitive OpenCode tests rerun under restricted capabilities. The port remains uncommitted and unpushed as of this documentation edit.

## Review notes

The DSH CLI routing, `AgentPath` handling, v1.3.0 `rtk pipe --filter` registrations, and installer ownership/symlink/managed-file safeguards were checked against the v1.3.0 APIs. The installer review covered project and user-scoped paths, dry-run/show behavior, and uninstall preservation of customized or unrelated files. Runtime lifecycle and filter checks above supplement that static review; they do not substitute for the Rust test suite or Clippy.

## Final quality-check execution record

The observations above preserve the earlier validation and installation history. The earlier not-run statement applies only to that earlier validation point. Quality validation is now **complete: formatting and Clippy passed, and the r3 test commands passed with restricted-capability coverage of the root-sensitive permission tests**. The unrestricted r2 failure remains recorded below.

- Baseline remains `b3693b49c56ce2bf8d6529600a8a586345a6f226`; the DSH port remains uncommitted and unpushed as of this documentation edit. The captain will commit/push separately.
- Installed `/usr/local/bin/rtk` SHA256 was reverified during validation as `aabf526732c8930a7d0e903b21e910bc2d82776feaafec3c3c7cd1ac5797a54f`.
- Toolchain directory: `/root/.rustup/toolchains/1.91.0-x86_64-unknown-linux-gnu/bin`.
- The first quality attempt failed before the checks: the systemd working directory was `/`, and literal `cargo metadata` exited with ``error: could not find `Cargo.toml` in `/` or any parent directory``. Evidence: `/root/rtk/dsh-v1.3.0-quality.log`.
- Both retries used explicit `WorkingDirectory=/root/rtk/v1.3.0-dsh`, with the same systemd resource limits: `CPUQuota=50%`, `MemoryMax=1280M`, `MemorySwapMax=1024M`, `TasksMax=64`.
- Both retries used `CARGO_BUILD_JOBS=1`, `CARGO_PROFILE_DEV_DEBUG=0`, `CARGO_PROFILE_TEST_DEBUG=0`.

### r2: formatting and Clippy passed; unrestricted tests stopped at permission assertions

- Managed job `bash-012b5191a505446a`, systemd unit `rtk-dsh-quality-r2`, completed with **exit code 101**. Evidence: `/root/rtk/dsh-v1.3.0-quality-r2.log`.
- Checks ran sequentially:
  1. `cargo fmt --all -- --check` — passed.
  2. `cargo fmt --manifest-path proxy/Cargo.toml --all -- --check` — passed.
  3. `cargo clippy --locked --all-targets -- -D warnings` — passed; the log records completion of the `dev` profile.
  4. `cargo test --locked --all -- --test-threads=1` — stopped at `init_opencode_test`: 9 passed, 2 failed.
- Exact failures:
  - `claude_setup_survives_opencode_install_failure`, at `tests/init_opencode_test.rs:288:5`: `the failed OpenCode install must still fail the command`.
  - `opencode_plugin_survives_read_only_claude_dir`, at `tests/init_opencode_test.rs:257:5`: `the read-only Claude dir must still fail the command`.
- Reason: both tests make a directory read-only with mode `0555` and expect the command's write to fail. The run was under root with DAC bypass capabilities, allowing those writes and causing the expected-failure assertions to fail. The restricted-capability rerun below restores the intended permission behavior without changing the tests.
- Summing r2's completed `test result:` lines gives **5,499 passed, 2 failed, 8 ignored, 0 measured, 0 filtered out**. This is an incomplete suite because Cargo stopped at the failing OpenCode target; it is not a full-suite passing result.

### r3: remaining suite and restricted OpenCode rerun passed

- Managed job `bash-83320c6caa83439b` completed with **exit code 0**. Evidence: `/root/rtk/dsh-v1.3.0-quality-r3.log`.
- Commands ran sequentially under the working directory, resource caps, and build/debug environment recorded above:
  1. `cargo test --locked --all -- --test-threads=1 --skip opencode_plugin_survives_read_only_claude_dir --skip claude_setup_survives_opencode_install_failure` — **6,015 passed, 0 failed, 8 ignored, 0 measured, 2 filtered out**, summed across 85 `test result:` lines. The OpenCode target contributed 9 passes and the 2 filtered permission tests. The run continued through the remaining integration tests, workspace crates, and doc-test targets.
  2. `setpriv --bounding-set=-dac_override,-dac_read_search cargo test --locked --test init_opencode_test -- --test-threads=1` — **11 passed, 0 failed, 0 ignored, 0 measured, 0 filtered out**, including both previously failing permission tests. Removing `CAP_DAC_OVERRIDE` and `CAP_DAC_READ_SEARCH` from the capability bounding set makes the mode-based permission checks effective for the spawned test commands.
- Across all 86 r3 `test result:` lines, the execution totals are **6,026 passes, 0 failures, 8 ignored, 0 measured, 2 filtered out**. Nine OpenCode passes occur in both commands, so the distinct passing-test count is **6,015 + 11 − 9 = 6,017**. The 2 filtered tests in the main command were both executed and passed in the restricted rerun; they are not outstanding skips. The 8 ignored tests remained ignored and were not executed. Repeated r2 passes are not added to this coverage count.
- Final status as of this edit: **complete**, with the unrestricted-root failure and its successful restricted-capability rerun both preserved. This documentation-only update ran no tests or builds and made no commit or push.
