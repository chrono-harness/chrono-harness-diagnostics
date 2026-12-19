# chrono-diagnostics

[简体中文](README.zh-CN.md) · [Contributor guide](CLAUDE.md) · [Setup and checks](.chrono-harness/USAGE.md) · [Product requirements](spec/catalog.json)

Use the Rust library to preserve typed error chains and record runtime events. The command connects other programs to a host's logging policy and expires old logs by creation time.

## Get started

Download the binary for your platform from [Releases](https://github.com/chrono-harness/chrono-harness-diagnostics/releases). Verify it against `SHA256SUMS` from the same release, install it outside the worktree and run `chrono-diagnostics --version`. Cargo consumers can pin the `chrono-diagnostics` package by repository URL and full commit.

Use the host checkout root for `ROOT`, the actual event source for `PRODUCER` and the operation name for `OPERATION`. Keep protocol stdout separate from your program's own output.

Usage and argument diagnostics use the first nonempty value of `LC_ALL`, `LC_MESSAGES` and `LANG`. Use `zh`, `zh-CN` or `zh_CN.UTF-8` for Chinese. Other settings default to English. Native errors and protocol values retain their original form.

<a id="回收到期日志"></a>
## Expire old logs

Run `chrono-diagnostics expire-logs-v1 ROOT` to remove eligible files under the existing [host policy](crates/diagnostics/src/runtime.rs) in `.chrono-harness/logging.json`. Without time-based retention, stdout is JSON `null`. Otherwise inspect `removed`, `legacy`, `busy` and `errors`.

| Exit | Result and next step |
| --- | --- |
| 0 | Success or a writer holds the lock. If busy, leave files in place and wait for the writer to finish. |
| 1 | At least one deletion failed. Keep the full JSON, check the path and cause in `errors`, and account for removals before fixing the failure. |
| 2 | Configuration, reading or result publication failed. Read stderr. If publication failed, inspect actual file state before retrying. |

<a id="记录独立命令的运行日志"></a>
## Log a standalone command

1. Start `chrono-diagnostics cli-events-v1 ROOT PRODUCER OPERATION PID` with the actual business process ID. Wait for one line of stdout containing `{"ready":true}`.
2. Send one JSON object per line on stdin. Use `{"diagnostic":"original error"}` for a diagnostic or `{"event":EVENT}` for an actual tracing-tunnel 0.1 event or span. Deliver command stdout directly to its consumer.
3. For native argument decoding failures, send `{"invalid_argument":{"argv_index":N,"bytes":[...]}}` with the original position and bytes for the host log and stderr. Report exit code 2.
4. Finish with `{"exit_code":N}` and wait for the child. Successful publication returns the operation's exit code. Malformed input, a missing terminal message or failed publication returns 2.

The host selects log level, directory, rotation and expiry.

<a id="接收宿主的结构化日志"></a>
## Forward structured events

Start `chrono-diagnostics trace-events-v1 ROOT PRODUCER` to send tracing events to an explicit caller stream under the host's level, rotation and expiry policy. Exchange one UTF-8 JSON value per line.

| Caller | Reply on stdout |
| --- | --- |
| Wait for initialization | `"ready"` |
| Send `{"event":EVENT}` with a tracing-tunnel 0.1 event | `"accepted"` after processing each event |
| Send `"finish"` | `{"finished":[...]}` and process exit |

During event handling and completion, service each `{"write":"..."}` or `"flush"` on the selected stream immediately. Reply with `"ok"` or `{"error":{"native_code":28,"kind":"StorageFull","custom_source":false,"message":"..."}}`. Use `null` for an unavailable native code. Logs are readable while work continues. The business process publishes its own original output and exit status.

Wait for process exit. Success yields an empty array and exit 0. Configuration, protocol or logging failures yield structured errors and exit 2. For a single native error on stderr, use `chrono-diagnostics trace-events-v1 --sink-only PRODUCER`. This mode writes and flushes only the caller's stream with standard events at INFO. Supplying a host root selects destinations under host policy.

## Investigate a failure

Keep the command, version, exit code and original outputs. Check command spelling, UTF-8 producer and operation names, and a positive PID. For an interrupted stream, preserve the conversation and error chain and identify the last acknowledgement. If both the operation and logging failed, keep both causes.

<a id="开发机检查原件"></a>
## Verify the library and preserve evidence

Run `mise exec -- ./check.sh` from this repository after [setup](.chrono-harness/USAGE.md#verify-a-change). Native checks use dedicated directories in `target/native-checks/`. Success releases them once readers exit. Copy failed or interrupted evidence within 24 hours. Maintenance in the main checkout reclaims expired directories after obtaining their leases. An explicit `CARGO_TARGET_DIR` lets the caller reuse and manage its own Cargo cache.

[FILEMAP](.chrono-harness/FILEMAP.json) requires actual proof roots for new or changed unclassified logic. Register pure information as data. Unchanged legacy logic can remain unknown. The production decisions for policy and rotation use `verify.diagnostics-runtime` and `verify.diagnostics-rolling`. Test roots check independent boundaries. Native tests inspect files and caller-visible results.

Proofs rely on `Path::components`, canonical spelling, metadata, native IO errors, bounded read bytes, Serde policy and generation header decoding, the clock and locks. The OS creates, rechecks, opens, writes, renames and deletes. Shared decision logic consumes these observations and preserves original errors. Deterministic directory creation races supply system call results. Actual file cases separately verify aliases and preservation.

The template enables `local_check_retention`. See [copy windows and maintenance](.chrono-harness/USAGE.md#local-check-evidence). GitHub Actions retains unit evidence for one day. Aggregate archives follow repository settings, 90 days at adoption.

Update behavior, acceptance and dependencies in the implementation PR. Run `mise exec -- chrono-spec list diagnostics` at the organization entry repository to browse the [catalog](spec/catalog.json). See the [SPEC protocol](https://github.com/chrono-harness/chrono-harness-main/blob/dev/spec/graph.md).
