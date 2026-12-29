#!/usr/bin/env bash
# Builds the release and puts what a user needs into dist/BryceReborn-<version>-windows-x64.zip.
# Nothing of Bryce 3D goes in: the program asks for the user's own copy at the first start.
set -e
cd "$(dirname "$0")/.."
v=$(sed -n 's/^version = "\(.*\)"/\1/p' crates/reborn-app/Cargo.toml | head -1)
name=BryceReborn-$v-windows-x64
# The .pdb with the line numbers stays here, in dist/symbols: it has this computer's folder names in
# it. crash.log has the file and line of a fault without it, and the address of `crash::watch`, by
# which the rest of its addresses can be looked up in the .pdb.
export CARGO_PROFILE_RELEASE_DEBUG=line-tables-only
# Nor do the folder names of this computer go into the programs.
here=$(pwd -W 2>/dev/null || pwd); home=${CARGO_HOME:-$HOME/.cargo}
home=$(cygpath -m "$home" 2>/dev/null || echo "$home")
flags=
for m in "$home=cargo" "$here=."; do
  flags="$flags\"--remap-path-prefix=${m//\//\\\\}\", \"--remap-path-prefix=$m\", "
done
cargo --config "target.x86_64-pc-windows-msvc.rustflags=[$flags]" build --release -q -p reborn-app -p reborn-cli
mkdir -p "dist/$name" dist/symbols
cp target/release/bryce-reborn.exe target/release/reborn-render.exe "dist/$name/"
rm -f "dist/$name/bryce_reborn.pdb"
cp target/release/bryce_reborn.pdb "dist/symbols/$name.pdb"
if grep -lq "$(basename "$HOME")" "dist/$name"/*.exe; then echo "a program names this computer's user folder" >&2; exit 1; fi
cp tools/package-readme.txt "dist/$name/README.txt"
sed 's/$/\r/' LICENSE > "dist/$name/LICENSE.txt"
python tools/notices.py
sed 's/$/\r/' THIRD-PARTY-NOTICES.txt > "dist/$name/THIRD-PARTY-NOTICES.txt"
python - "$name" <<'PY'
import os, sys, zipfile
n = sys.argv[1]
with zipfile.ZipFile(f"dist/{n}.zip", "w", zipfile.ZIP_DEFLATED, compresslevel=9) as z:
    for f in sorted(os.listdir(f"dist/{n}")):
        z.write(f"dist/{n}/{f}", f"{n}/{f}")
print(f"dist/{n}.zip", os.path.getsize(f"dist/{n}.zip") // 1024, "KB")
PY
