#!/bin/bash
# Run only after editing agents have released all source files.
set -euo pipefail
cd "$(dirname "$0")/.."
export PATH="$HOME/.cargo/bin:$PATH"
cargo check --locked
cargo build --locked --release
python3 tests/test_policy_regressions.py
FEATHER_TEST_BIN="$PWD/target/release/feather" python3 tests/test_web_bridge.py
python3 tests/test_packaging.py
for script in module/*.sh module/bin/*.sh; do sh -n "$script"; done
bash tools/build_arm64.sh
# Execute the real packaged AArch64 ELF using a private wrapper on x86 hosts.
wrapper=$(mktemp /tmp/feather-arm64.XXXXXX)
trap 'rm -f "$wrapper"' EXIT
printf '#!/bin/sh\nexec /usr/bin/qemu-aarch64-static "%s/module/bin/feather" "$@"\n' "$PWD" > "$wrapper"
chmod 0755 "$wrapper"
"$wrapper" version
FEATHER_TEST_BIN="$wrapper" bash tests/run_tests_wsl.sh
python3 -c 'from tools.build_info import verify; print(verify())'
