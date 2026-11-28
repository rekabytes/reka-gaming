# Dependency map: Ascendara reference

Researched 2026-11-25 from the public Ascendara repo and docs. Not implemented in
Reka yet. Reka ships Windows + macOS only, so Linux rows are reference only.

## Windows game runtimes (the real catalogue)

Source: `src/pages/Welcome.jsx` lines 88-102, `DEPENDENCIES` array. Exact installer
filenames, verified from source, not from the docs summary:

| Name | Installer file |
| --- | --- |
| .NET Framework | `dotNetFx40_Full_x86_x64.exe` |
| DirectX | `dxwebsetup.exe` |
| OpenAL | `oalinst.exe` |
| Visual C++ | `VC_redist.x64.exe` |
| XNA Framework | `xnafx40_redist.msi` |

Docs equivalent: `getting-started/usage.md` step 13. The docs say "if you've played
games on this PC before, you can skip this step", and reinstall lives in
Settings > Application Components. So Skip is a first-class choice, not a warning.

Install mechanism: `electron/modules/system/dependency-installer.js`. Runs the
installer elevated via PowerShell `Start-Process -Verb RunAs -Wait -PassThru`.
`.msi` goes through `msiexec /i ... /passive /norestart`.

### Verified installer URLs (checked 2026-11-25, HTTP 200 from the vendor)

Reka downloads from the vendor, not from Ascendara's CDN.

| Runtime | URL |
| --- | --- |
| Visual C++ | `https://aka.ms/vs/17/release/vc_redist.x64.exe` |
| .NET Framework 4 | `https://download.microsoft.com/download/9/5/A/95A9616B-7A37-4AF6-BC36-D6EA96C8DAAE/dotNetFx40_Full_x86_x64.exe` |
| DirectX | `https://download.microsoft.com/download/1/7/1/1718CCC4-6315-4D8E-9543-8E28A4E18C4C/dxwebsetup.exe` |
| XNA Framework 4 | `https://download.microsoft.com/download/a/c/2/ac2c903b-e6e8-42c2-9fd7-bebac362a930/xnafx40_redist.msi` |
| OpenAL | `https://openal.org/downloads/oalinst.zip` (a ZIP; `oalinst.exe` inside) |

Do: read the real URL off the vendor page. Trap: guessing a download.microsoft.com
GUID. Why: two invented GUIDs returned 404; only URLs read from a vendor page
resolved. XNA came from microsoft.com/download/details.aspx?id=20914.

Success exit codes are NOT just 0. `isSuccessfulDependencyExit` accepts
`0, 1638, 1641, 3010, 0x80070666`:
- 1638 / 0x80070666 = another version already installed
- 1641 / 3010 = success, reboot required
Treat those as success or a normal machine reports a false failure.

## macOS

Most index entries are Windows games, so macOS needs a translation stack. Two
separate paths in Ascendara:

1. **Highball** (default on Apple Silicon). `electron/modules/compat/highball.js`.
   Wraps https://github.com/gauthierpiarrette/highball (GPL-3.0). Renderers: DXMT,
   D3DMetal, DXVK. Needs Rosetta 2 even on a native build, because the engine is
   x86_64.
   - Rosetta check: `arch -x86_64 /usr/bin/true` succeeds
   - Rosetta install: `softwareupdate --install-rosetta --agree-to-license` (admin)
   - Apple Silicon check: `sysctl -n hw.optional.arm64`
   - Readiness = rosetta AND engine complete AND shared bottle on that engine
   - Engines downloaded on demand, sizes from `engine-manifest.json`
   - D3DMetal has a licence the user must accept; tracked as `d3dmetalAccepted`
2. **Wine** via Homebrew (`brew install --cask --no-quarantine wine-stable`).
   `wine-setup.js` searches `/opt/homebrew/bin`, `/usr/local/bin` plus PATH, so a
   Homebrew install is found even when the app's PATH lacks it.

Both need Command Line Tools (`xcode-select --install`) for codesigning.
macOS 12 Monterey or newer.

## Helper tools: bundled, NOT user dependencies

`developer/creating-the-tools.md`. Users install no Python or Node.

| Tool | Windows | macOS |
| --- | --- | --- |
| Downloader / Game Handler / Crash Reporter (Rust) | bundled | bundled |
| Notification Helper | bundled | bundled |
| Language Translation | on demand | bundled |
| Ludusavi (backups) | on demand | on demand |

On-demand sidecars come from `cdn.ascendara.app`.

**No 7-Zip or UnRAR dependency.** `binaries/AscendaraDownloader/src/archive.rs`
detects and extracts ZIP, RAR and 7z in-process using Rust crates (`unrar`,
`sevenz_rust2`). It sniffs magic bytes, handles split archives (`.7z.001`) and SFX
stubs. Reka's current probe for a `7z` binary is therefore wrong in principle:
extraction should be a crate, not a user-installed tool.

## Verified presence markers (from Ascendara core/config.js, 2026-11-25)

My first Windows detection was wrong for ALL FIVE runtimes. The authoritative map
is `DEPENDENCY_REGISTRY_PATHS` in `electron/modules/core/config.js`:

| Runtime | Real check |
| --- | --- |
| .NET 4 | `HKLM\SOFTWARE\Microsoft\NET Framework Setup\NDP\v4\Full` value `Install` == 1 |
| DirectX | FILE `%SystemRoot%\System32\d3dx9_43.dll` (legacy D3DX, June 2010) |
| OpenAL | FILE `%SystemRoot%\System32\OpenAL32.dll` |
| Visual C++ | `HKLM\SOFTWARE\Microsoft\DevDiv\VC\Servicing\14.0\RuntimeMinimum` value `Install` |
| XNA 4 | `HKLM\SOFTWARE\WOW6432Node\Microsoft\XNA\Framework\v4.0` value `Installed` |

Do: check a named flag value or a real DLL. Trap: testing that a registry KEY
exists. Why: `HKLM\SOFTWARE\Microsoft\DirectX` is present on every modern Windows
install, so it proves nothing about the legacy runtime older games need. Their
source comments say exactly this.

Windows catalogue itself is complete: those five are the whole `DEPENDENCIES`
array in Welcome.jsx. No x86 VC++, no WebView2, no PhysX. Ludusavi and SteamCMD
are optional sidecars, not onboarding dependencies.

## macOS: Rosetta is NOT enough (added 2026-11-25)

`crates/backend/src/compat.rs` now reports Wine, Homebrew and Rosetta, plus
`canRunWindowsGames`. Wine is what runs the game; Rosetta only translates x86_64.

- Detect `wine` then `wine64`, searching `/opt/homebrew/bin` and `/usr/local/bin`
  explicitly. A Finder-launched app does not inherit the shell PATH.
- Install with `brew install --cask wine-stable` (cask verified on
  formulae.brew.sh, version 11.0_1, depends on gstreamer-runtime).
- Rosetta is only required on Apple Silicon; an Intel Mac runs x86 natively.
- Field names are camelCase: `appleSilicon`, `canRunWindowsGames`. There is no
  `ready` field; a test pins this because the UI silently broke on that guess.

Still missing: a bundled engine (Highball/GPTK) for Apple Silicon, which is
Ascendara's default path. System Wine works but is the weaker option there.

## Implemented in Reka (2026-11-25)

- `crates/backend/src/runtimes.rs`: the five-runtime catalogue with verified URLs,
  silent switches, `Package` kind, and a `u32` exit-code policy. `is_present()`
  reads registry markers via `reg query`.
- `crates/backend/src/install.rs`: downloads with `ureq`, unzips OpenAL with `zip`,
  runs elevated via PowerShell `Start-Process -Verb RunAs` (UAC). macOS installs
  Rosetta through `osascript ... with administrator privileges`, which raises the
  native password dialog.
- Commands `install_dependencies` and `install_one` are `async`, so Tauri runs them
  on the blocking pool and the window stays responsive.
- Onboarding installs when the user picks Install, shows one result row per
  runtime, offers Retry per failure, and flags a needed reboot.
- Outcome states `installed | already | reboot | skipped | failed` are pinned by a
  test in each layer, because the CSS keys off the same strings.

Do: use `u32` for Windows exit codes. Trap: `i32`. Why: `0x80070666` overflows
`i32` and fails to compile; Windows reports these unsigned.

Do: use `Error::new(Code::Io, msg)` plus `.with_detail(...)`. Trap: inventing
`Error::from_io` or `.with_action`. Why: `error.rs` only exposes `new` and
`with_detail`; read it before calling.

Still missing: no Wine/Highball engine path yet, so Windows games cannot actually
run on macOS. Rosetta alone is not enough.

## Historical gap (now closed)

`crates/backend/src/setup.rs` probes only: vcredist + directx on Windows;
xcode-clt, git, 7z on macOS. Missing the whole Windows runtime catalogue, Rosetta,
and any Wine/Highball path. `where /Q` and `dxdiag /?` are presence hacks, not real
version probes; VC++ presence is properly a registry check.
Do: model runtimes as a catalogue with installer + exit-code policy.
Trap: assuming `which` finds a redistributable. Why: they register, not add to PATH.
