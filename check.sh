#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")"
if [[ $# -eq 0 ]]; then
  /bin/sh .chrono-harness/ci/install.sh
  export PATH="$PWD/.chrono-harness/bin:$PATH"
  export CHRONO_CHECK_SOURCE=${CHRONO_CHECK_SOURCE:-local}
  exec .chrono-harness/bin/chrono-harness check
fi
if [[ $# == 1 && $1 == --native ]]; then
  exec chrono-host-bootstrap native-scratch run /bin/bash ./check.sh --native-in-directory
fi
if [[ $# -ne 1 || $1 != --native-in-directory ]]; then
  echo 'usage: ./check.sh [--native]' >&2
  exit 2
fi
scratch=${CHRONO_NATIVE_SCRATCH:?missing native check directory}
export TMPDIR="$scratch"
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$scratch/cargo}"
cargo fmt --check --manifest-path crates/diagnostics/Cargo.toml
cargo fmt --check --manifest-path crates/diagnostics-tests/Cargo.toml
product=crates/diagnostics/Cargo.toml
# Measure the real host linker inputs for issue #101 in this candidate.
if [ "$(uname -s)" = Linux ]; then
  cat > "$scratch/trace-cc" <<'LINKER'
#!/bin/sh
trace=$(mktemp "$CHRONO_NATIVE_SCRATCH/link-trace.XXXXXXXX")
printf '%s\n' "$@" > "$trace.argv"
/usr/bin/cc -Wl,--trace "$@" > "$trace"
status=$?
cat "$trace"
exit "$status"
LINKER
  chmod 700 "$scratch/trace-cc"
  export RUSTFLAGS="${RUSTFLAGS:+$RUSTFLAGS }-C linker=$scratch/trace-cc"
fi
export RUSTC_LOG=rustc_codegen_ssa::back::link=info
if cargo build --locked --message-format=json-render-diagnostics --manifest-path "$product" > "$scratch/build.jsonl" 2>"$scratch/product-link.log" &&
   cargo test --locked --manifest-path crates/diagnostics-tests/Cargo.toml 2>"$scratch/tests-link.log"; then
  :
else
  status=$?
  cat "$scratch/"*-link.log >&2
  exit "$status"
fi
python3 - "$scratch/product-link.log" "$scratch/tests-link.log" <<'OBSERVE'
import hashlib
import json
from pathlib import Path
import os
import re
import shlex
import shutil
import subprocess
import sys

def command(*args):
    return subprocess.check_output(args, text=True).strip()

def observe(path):
    path = Path(path).absolute()
    if not path.is_file():
        print(json.dumps({"missing": str(path)}))
        return
    links = []
    resolved = Path(path.anchor)
    for part in path.parts[1:]:
        resolved = resolved / part
        while resolved.is_symlink():
            target = os.readlink(resolved)
            links.append([str(resolved), target])
            resolved = Path(os.path.normpath(resolved.parent / target))
    with path.open("rb") as f:
        digest = hashlib.sha256()
        for block in iter(lambda: f.read(1 << 20), b""):
            digest.update(block)
    print(json.dumps({"path": str(path), "resolved": str(resolved),
                      "links": links, "length": path.stat().st_size, "sha256": digest.hexdigest()}))

paths = set()
sysroot = Path(command("rustc", "--print", "sysroot"))
sdk = Path(command("xcrun", "--show-sdk-path")) if sys.platform == "darwin" else None
system_libraries = set()
link_commands = 0
for log in sys.argv[1:]:
    for line in Path(log).read_text().splitlines():
        if "rustc_codegen_ssa::back::link " not in line or "-o" not in line:
            continue
        argv = shlex.split(line)
        link_commands += 1
        for index, arg in enumerate(argv):
            if arg.startswith(str(sysroot) + "/") and Path(arg).is_file():
                paths.add(arg)
            if arg.startswith("-l") and len(arg) > 2:
                system_libraries.add(arg[2:])
            if arg == "-isysroot":
                sdk = Path(argv[index + 1])
print(json.dumps({"link_commands": link_commands, "sysroot": str(sysroot),
                  "sdk": str(sdk), "libraries": sorted(system_libraries)}))
if sdk:
    for tool in ("cc", "clang", "ld", "ar"):
        paths.add(command("xcrun", "--find", tool))
else:
    trace_dir = Path(sys.argv[1]).parent
    traces = list(trace_dir.glob("link-trace.*"))
    print(json.dumps({"actual_link_driver_calls": sum(p.suffix == ".argv" for p in traces)}))
    for trace in traces:
        for line in trace.read_text().splitlines():
            path = Path(line.strip().split("(", 1)[0])
            if path.is_absolute() and path.is_file() and not str(path).startswith(str(Path(sys.argv[1]).parent) + "/"):
                paths.add(os.path.normpath(path))
    for name in ("cc", "ld", "as", "ar"):
        path = shutil.which(name)
        if path:
            paths.add(path)
    paths.add(command("/usr/bin/cc", "-print-prog-name=collect2"))
for tool in ("cargo", "rustc", "rustfmt"):
    paths.add(command("rustup", "which", tool))
for tool in ("git", "bash", "rustup", "cargo", "rustc", "mise", "cc", "ar", "verus", "chrono-host-bootstrap"):
    tool_path = shutil.which(tool)
    if tool_path:
        paths.add(tool_path)
paths.update(("/bin/bash", "/usr/bin/git"))
# The same absolute Git program identifies both macOS host policies.
print(json.dumps({"system_git_version": command("/usr/bin/git", "--version")}))
for name in sorted(system_libraries) if sdk else []:
    path = sdk / "usr/lib" / ("lib" + name + ".tbd")
    paths.add(str(path))
    if path.is_file():
        for install_name in re.findall(r"/usr/lib/system/lib[A-Za-z0-9_+.\-]+[.]dylib", path.read_text()):
            member = sdk / (install_name[1:-len(".dylib")] + ".tbd")
            paths.add(str(member))
for path in sorted(paths):
    observe(path)
OBSERVE

coverage_failure() {
  echo "E_VERUS_COVERAGE: $*" >&2
  exit 1
}

# Read the exact library selected by Cargo in the build of the tested executable.
stem=$(chrono-host-bootstrap select-native-cargo-library "$(pwd -P)/$product" "$scratch/build.jsonl") ||
  coverage_failure "native library was not identified"
chrono-host-bootstrap check-compiler-sources native "$stem" \
  src/verified_error.rs src/error.rs src/verified_rolling.rs src/rolling.rs src/verified_runtime.rs src/runtime.rs src/trace_events.rs || coverage_failure "native library differs from required sources"
