# The build script that the shared release workflow runs (.github/release.json), from the repo root.
$ErrorActionPreference = 'Stop'
cargo build --release --locked
if ($LASTEXITCODE) { exit $LASTEXITCODE }
# The exe embeds uapmd_shim.dll, so the DLL is checked where it was built.
python ../cat-plugin-player/scripts/crt_linkage.py target/release/audio-plugin-keyboard.exe target/shim/out/uapmd_shim.dll
if ($LASTEXITCODE) { exit $LASTEXITCODE }
# The exe embeds the player's Migemo dictionary. The workflow packages only files inside this repo.
New-Item -ItemType Directory -Force target/licenses | Out-Null
Copy-Item ../cat-plugin-player/assets/migemo/LICENSE_* target/licenses/
