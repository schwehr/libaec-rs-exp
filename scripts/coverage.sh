#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
COV_DIR="${ROOT_DIR}/target/coverage"
BUILD_DIR="${ROOT_DIR}/target/coverage-build"

HOST_TRIPLE="$(rustc -vV | awk '/^host: /{print $2}')"
RUST_LLVM_BIN="$(rustc --print sysroot)/lib/rustlib/${HOST_TRIPLE}/bin"

find_llvm_tool() {
    local name="$1"
    local legacy="$2"
    if [[ -x "${RUST_LLVM_BIN}/${name}" ]]; then
        echo "${RUST_LLVM_BIN}/${name}"
    elif command -v "${legacy}" >/dev/null 2>&1; then
        command -v "${legacy}"
    elif command -v "${name}" >/dev/null 2>&1; then
        command -v "${name}"
    else
        echo "ERROR: Could not find ${name} or ${legacy}. Install rustup component 'llvm-tools'." >&2
        exit 1
    fi
}

LLVM_PROFDATA="${LLVM_PROFDATA:-$(find_llvm_tool llvm-profdata llvm-profdata-22)}"
LLVM_COV="${LLVM_COV:-$(find_llvm_tool llvm-cov llvm-cov-22)}"

rm -rf "${COV_DIR}"
mkdir -p "${COV_DIR}"

export CARGO_INCREMENTAL=0
export RUSTFLAGS="-C instrument-coverage"
export LLVM_PROFILE_FILE="${COV_DIR}/libaec-%p-%m.profraw"

cargo test --manifest-path "${ROOT_DIR}/Cargo.toml" --workspace --target-dir "${BUILD_DIR}"

PROFDATA="${COV_DIR}/libaec.profdata"
"${LLVM_PROFDATA}" merge -sparse "${COV_DIR}/"*.profraw -o "${PROFDATA}"

OBJECTS=()
while IFS= read -r exe; do
    if [[ -n "${exe}" && -x "${exe}" ]]; then
        OBJECTS+=("${exe}")
    fi
done < <(
    cargo test --manifest-path "${ROOT_DIR}/Cargo.toml" --workspace --no-run \
        --message-format=json --target-dir "${BUILD_DIR}" 2>/dev/null \
    | python3 -c '
import json, sys
seen = set()
for line in sys.stdin:
    line = line.strip()
    if not line.startswith("{"):
        continue
    msg = json.loads(line)
    if msg.get("reason") == "compiler-artifact":
        exe = msg.get("executable")
        if exe and exe not in seen:
            seen.add(exe)
            print(exe)
'
)

if [[ -x "${BUILD_DIR}/debug/graec" ]]; then
    OBJECTS+=("${BUILD_DIR}/debug/graec")
fi

OBJ_ARGS=("${OBJECTS[0]}")
for exe in "${OBJECTS[@]:1}"; do
    OBJ_ARGS+=("--object" "${exe}")
done

IGNORE_RE='(/.cargo|/rustc|/tests/|build\.rs)'

REPORT="$("${LLVM_COV}" report \
    --instr-profile="${PROFDATA}" \
    --ignore-filename-regex="${IGNORE_RE}" \
    "${OBJ_ARGS[@]}")"

echo "${REPORT}"

if [[ "${SHOW_UNCOVERED:-0}" == "1" ]]; then
    "${LLVM_COV}" show \
        --instr-profile="${PROFDATA}" \
        --ignore-filename-regex="${IGNORE_RE}" \
        "${OBJ_ARGS[@]}" \
    | python3 -c '
import sys
cur = ""
for line in sys.stdin:
    s = line.rstrip("\n")
    if s.startswith("/") and s.endswith(":"):
        cur = s
    elif "|      0|" in s or "|     0|" in s or "|    0|" in s:
        if cur:
            print("\n=== " + cur)
            cur = ""
        print(s)
'
fi

python3 - "${REPORT}" <<'PYEOF'
import sys

report = sys.argv[1]
total_line = None
for line in report.splitlines():
    if line.startswith("TOTAL "):
        total_line = line
        break

if not total_line:
    print("ERROR: Could not find TOTAL row in llvm-cov report", file=sys.stderr)
    sys.exit(1)

parts = total_line.split()
# Columns: Filename Regions Missed Cover Functions Missed Executed Lines Missed Cover [Branches ...]
pcts = [float(p.rstrip("%")) for p in parts if p.endswith("%")]
if len(pcts) < 3:
    print(f"ERROR: Unexpected TOTAL row format: {total_line}", file=sys.stderr)
    sys.exit(1)

region_cov, func_cov, line_cov = pcts[0], pcts[1], pcts[2]
print(f"\nCoverage summary -> Regions: {region_cov:.2f}%, Functions: {func_cov:.2f}%, Lines: {line_cov:.2f}%")

threshold = 99.0
if region_cov < threshold or func_cov < threshold or line_cov < threshold:
    print(f"ERROR: Coverage below {threshold:.2f}% threshold!", file=sys.stderr)
    sys.exit(1)
PYEOF
