# Develop chrono-harness-diagnostics

[简体中文](USAGE.zh-CN.md) · [Product guide](../README.md) · [Contributor guide](../CLAUDE.md) · [Project directory](https://github.com/chrono-harness/chrono-harness-main)

Use `dev` for development and pull requests. Stable versions ship from `main`.

## Install the tools

From the checkout root, trust this configuration once. At the start of a task, run setup and reread [AGENTS.md](../AGENTS.md) or [CLAUDE.md](../CLAUDE.md) after it succeeds. Setup refreshes the managed English instructions.

```sh
mise trust
mise run harness-setup
```

Each ordinary setup resolves the latest public stable release of all 21 selected Chrono commands. The [template answers](template-answers.yml) set `tool_install_channels` to `stable` with no `tool_versions` overrides. The [installation request](installer/request.json) applies that choice to each command. The same rules apply on branches, tags and detached HEAD.

To try the latest previews once, run `CHRONO_TOOL_CHANNEL=preview mise run harness-setup`. You can also specify `stable` or an exact `v` tag. Rerun ordinary setup to restore the repository selection. For a persistent exception, select the tool in `tool_versions` and update the installation request and its deployment checks together.

After setup the [mise selection recipe](../.config/mise/conf.d/selected-chrono-harness.toml) reads versions and platform checksums from `.chrono-harness/state/tool-selection/versions.toml`. Check the active path with `mise which chrono-diagnostics`. The [base recipe](../.config/mise/conf.d/chrono-harness.toml) supplies defaults before setup and pairs Rust with Verus. Dedicated CI uses [fixed Actions](ci/fixed-components/action.yml) and [install.sh](ci/install.sh). Dependency PRs update the fixed Actions. Check the execution receipts for the versions each environment used.

<a id="本仓验证"></a>
## Verify a change

From the repository root run `mise exec -- ./check.sh`. See the [product](../crates/diagnostics) and [native tests](../crates/diagnostics-tests).

Local and GitHub checks share a Git delta, proof roots and native test registrations. Units collect the selected Verus results and native test receipts. The aggregate job reads the originals. Linux x86_64 and macOS arm64 use separate configurations. Git comes from `PATH`. Fetching the target branch requires `git fetch --no-write-fetch-head`, available since [Git 2.29](https://github.com/git/git/blob/v2.29.0/Documentation/RelNotes/2.29.0.txt). Receipts record actual command results.

The no-argument entry installs registered tools and runs `chrono-harness check` with the caller's `PATH`. Native arguments select Host Bootstrap v0.1.29 from [ci/seeds](ci/seeds) for `component-check-v1`. [Native registration](ci/native-check.json) identifies product and test manifests, seven native library sources and diagnostic line numbers. The native entry uses `/bin/bash` and supports macOS Bash 3. The [Rust toolchain](../rust-toolchain.toml) compiles locked dependencies. The six product and test roots and the [host adapter root](ci/host_adapters.rs) use Verus JSON proof and dependency outputs. Checks preserve tool probes and child receipts. See [proof registration](projects.json) and [tool admission](https://github.com/chrono-harness/chrono-harness-main/issues/277).

<a id="开发机检查原件"></a>
## Local check evidence

[Retention policy](retention.json) starts with a 24-hour window for the originals that unit reports, aggregation and debugging consume. On first adoption, setup initializes missing policy. Commit the file. The host then owns it, including across changes in template options. Earlier unregistered files remain with their producer.

Copy needed reports and originals to durable storage within the window and verify digests. For successful full checks Runner releases the fixed slot `.chrono-harness/state/collection/check.json` and references after expiry once readers and handoffs permit it.

The native entry starts builds and tests through `chrono-host-bootstrap native-scratch run PROGRAM [ARG ...]`. Each child uses its own `CHRONO_NATIVE_SCRATCH`. Successful runs can release it once readers exit. Failed or interrupted runs keep it for 86400 seconds and active leases continue protecting it.

Run `mise run harness-maintain-checks` for one maintenance pass over both reports and build directories. If the host connects this command to event maintenance, the coordinator lease holder invokes it on a business event. The template supplies the command only. Reclamation requires a successful pass after expiry and reader release. Without events or manual maintenance, expired items can still occupy disk.

## Check a pull request

Run `mise exec -- chrono-pr pr-reminders` for local reminders. Query GitHub with `mise exec -- chrono-pr pr-status --pr NUMBER --head-sha SHA` using the PR number and full head commit.

## Change the template language

Select English or Simplified Chinese in a clean checkout. Commit generated files together with the answers.

```sh
uvx --from copier==9.19.1 copier update --vcs-ref :current: --answers-file .chrono-harness/template-answers.yml --skip-answered --ask language
```

<a id="工作树自动维护"></a>
## Automatic worktree maintenance

After setup or a tool upgrade, run `mise run harness-bind-scratch` in the primary checkout. It records the absolute path of the selected Host Bootstrap after checking its platform digest. If one service already manages several repositories, use `CHRONO_WORKTREE_TIMER=off mise run harness-setup` before binding. Refresh that service's registered scope when [worktree.json](worktree.json) changes.

For a handed-off and leased worktree, the [adapter](maintain-linked.sh) checks the executable against the primary checkout's selection again and runs `native-scratch maintain 86400` in the target. Check `linked_scratch_maintenance` in the worker report for the result. A missing or stale binding leaves the scratch in place. Repeat setup and binding in the primary checkout. Preserve failed checks for at least 24 hours after the last write. This operation leaves reports and source alone.

Running `mise run harness-setup` from the main checkout installs the [pinned worker](maintenance-worker.toml). Every two hours it checks this repository's [cleanup policy](cleanup.json). After six continuous idle hours in a linked worktree, the worker checks for active users and preserves the source before cleanup. The original branch stays unchanged. Protected directories stay in place. For recovery, use the [worktree instructions](https://github.com/chrono-harness/chrono-harness-worktree/blob/v0.1.36/README.md#到期工作树在哪一轮进入清理) to find the original commit, index and working tree references in the receipt.

CI and linked checkouts skip installation. `CHRONO_WORKTREE_TIMER=off mise run harness-setup` skips installation for this invocation only. To disable an installed service, run `mise exec -- chrono-worktree host-maintenance-uninstall --host-root . --label-prefix chrono.worktree` from the main checkout.
