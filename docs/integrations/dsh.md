# DeepSeek Harness (DSH)

RTK provides a Cordis Host plugin for DeepSeek Harness 0.2.2-rc.1 or newer. It automatically compresses supported completed `bash` stdout through `rtk pipe`, using DSH's `tools/post-execute` result replacement API. No DSH source changes are required.

## Install and activate

Install an RTK build containing this adapter, and make `rtk` available on the PATH inherited by the DSH server. The adapter is compatible with both the default RTK build and the Apache-2.0 core build (`cargo build --release --no-default-features`). The default build also includes the separately licensed engine; see the repository license documentation.

Generate the bundle:

```sh
rtk init --agent dsh --dry-run  # preview the project destination
rtk init --agent dsh            # generate .rtk/dsh in this project
# Or generate the user-wide bundle:
rtk init -g --agent dsh
```

The command prints the absolute generated bundle path. In DSH's Plugin Manager, install that directory as a local bundle and enable **RTK output compression** in the profile running your sessions. An agent with the `plugin_manager` tool can install it with:

```json
{"action":"install_bundle","target":"/absolute/path/printed/by/rtk/init"}
```

`rtk init` materializes the bundle; it does not edit a DSH profile or activate a plugin. Installation applies to every session using the selected profile, including when the bundle was generated in one project. Generate a global bundle if project deletion should not break the installation. Replacing an already loaded bundle requires restarting DSH to load the updated JavaScript.

To install directly from a source checkout during development, use the absolute path to `hooks/dsh` as the bundle target. This bundle has no package dependencies or install scripts.

## Supported output

The first adapter version recognizes simple invocations of:

| Command | RTK pipe filter |
| --- | --- |
| `cargo test` with ordinary text output | `cargo-test` |
| `pytest` with a recognized completed-run summary | `pytest` |
| `ctest`, including `--output-on-failure` | `ctest` |
| `git diff`, optionally `--cached` or `--staged` | `git-diff` |

Commands containing shell operators, substitutions, quotes, newlines, wrappers, custom formats, or machine-readable formats pass through. Ordinary `git log` and `git status` also pass through: the existing pipe filters for these expect a specific RTK-produced log format or porcelain status, respectively. Other commands and built-in read/search tools are outside this adapter's automatic coverage. You can still explicitly use normal `rtk` commands.

Only complete foreground stdout between 256 bytes and 1 MiB is eligible. The plugin keeps a filtered result only if it is nonempty and strictly smaller in UTF-8 bytes. The filter process has a two-second deadline. Filter errors, missing RTK, warnings on stderr, timeouts, cancellation, output truncation, and sandbox failures all preserve the original result. Background and timeout-promoted jobs pass through.

## Execution and permissions

DSH executes the original command once, with its own guards, approval policy, jobs, and sandbox. The plugin then runs the fixed command `rtk pipe --filter NAME` through the same shell service, sending stdout as stdin rather than inserting output into shell code. It resolves the calling session's standing sandbox policy; it does not carry a one-shot permission escalation into the filter.

The plugin changes only the stdout text in DSH's canonical result. The original cwd, exit code (including failures), stderr, signal, sandbox metadata, and additional contexts stay intact. Other post-execution listeners can block or replace content; those decisions are honored. DSH renders and persists the accepted result through its standard output contract.

This integration does not call the RTK rewrite hook, import Claude permissions, run RTK pipelines, or compress provider API traffic. `rtk pipe` currently does not record savings in `rtk gain`, so the dashboard does not count this adapter's automatic reductions. Reduction percentages refer to output bytes, not API billing. For full output, use `rtk bypass cargo test` (or another explicit bypass command); this adapter leaves it untouched.

## Update and uninstall

Rerun the same `rtk init --agent dsh` command to update files that still match the generated manifest. Initialization refuses to overwrite modified managed files or files it does not own. Keep custom files separately if you want automatic updates.

First disable or remove **RTK output compression** in DSH's Plugin Manager. Then remove the generated files:

```sh
rtk init --agent dsh --uninstall
# For the global destination:
rtk init -g --agent dsh --uninstall
```

Uninstall removes unchanged managed files and preserves user edits and unrelated files. Removing files alone does not remove the DSH profile's bundle registration.

## Verify and troubleshoot

In a DSH session with the bundle enabled, run an eligible command with enough output, such as `cargo test`. Compare the stdout with `rtk bypass cargo test`; the original exit code and stderr should remain visible in both cases. Short output or output that the filter cannot shrink is intentionally unchanged.

If output is unchanged, check the enabled plugin row, server PATH (`rtk --version`), command eligibility, output size, and sandbox policy. With a read-only sandbox, filters that attempt to save a tee file can fail; raw output remains available. `rtk hook check` diagnoses command-rewrite paths; it cannot establish whether this DSH result plugin is active. Use Plugin Manager to inspect activation.

Development checks:

```sh
node --check hooks/dsh/index.js
node --test hooks/dsh/test.mjs
cargo test dsh
```
