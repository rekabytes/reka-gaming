
## Library detection research (2026-11-28, read-only)

Ascendara detects already-installed games via THREE routes:

1. Own library records: games.json per download directory + per-folder
   {name}.ascendara.json sidecars; additionalDirectories in settings are all
   scanned; _isDeleted tombstones kept for re-import stub reuse.
2. Launcher import (launcher-discovery.js, 733 lines): steam/epic/gog/
   ubisoft/battlenet. Steam: registry SteamPath (win) or ~/Library/
   Application Support/Steam (mac) -> libraryfolders.vdf -> every
   appmanifest_{id}.acf; stateflags & 4 = fully installed; skips appid
   228980 (redist), DLC/tool/music types, SUPPORT_TITLE regex; installdir
   must stay inside steamapps/common (path-escape checks). Epic:
   ProgramData/Epic/.../Manifests/*.item JSON. GOG/Ubisoft/Battle.net:
   registry keys (GOG.com\Games, Ubisoft\Launcher\Installs, Uninstall
   hive). Exe picked from manifest metadata (displayicon/exe fields) then
   largest-non-helper fallback. Launch via launcher URIs (steam://
   rungameid etc) so the launcher owns DRM/updates.
3. Manual folder import (ImportGamesDialog + executableScan.js): largest
   .exe that isn't installer/redist/crash tool; repack setup.exe detected
   separately.

Import (launcher-import.js): dedupe by launcher+launcherId OR normalized
name OR normalized exe path; writes into games.json atomically (tmp+rename);
assets fetched from SteamGrid into games/imported/{sha256(launcher:id)[:24]};
imported records: online:false, version:"-1". Symlink checks on asset dirs.
