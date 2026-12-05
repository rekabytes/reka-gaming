//! The command surface the Svelte frontend calls. Logic lives in the crates.

mod provider_window;
mod updater;

use reka_backend::catalog::Catalog;
use reka_backend::download::{self, Progress, Receipt};
use reka_backend::install::Outcome;
use reka_backend::setup::{Dependency, Location};
use reka_backend::{runtimes, AppStatus, Error, Platform};

#[tauri::command]
fn app_status() -> Result<AppStatus, Error> {
    Ok(reka_backend::status())
}

#[tauri::command]
fn platform_info() -> Result<Platform, Error> {
    Ok(reka_backend::platform())
}

/// Real folders on this machine, for the library picker.
#[tauri::command]
fn suggested_locations() -> Result<Vec<Location>, Error> {
    let list = reka_backend::setup::suggested_locations();
    if list.is_empty() {
        // Never hand the UI an empty picker with no explanation.
        return Err(Error::new(
            reka_backend::Code::Io,
            "Reka could not find a drive to offer.",
        ));
    }
    Ok(list)
}

/// Validate a typed or picked path without creating anything.
#[tauri::command]
fn check_folder(path: String) -> Result<Location, Error> {
    reka_backend::setup::check_folder(&path)
}

/// Which required runtimes are present on this machine.
#[tauri::command]
fn dependency_report() -> Result<Vec<Dependency>, Error> {
    Ok(reka_backend::setup::dependencies())
}

/// Install everything the user agreed to.
///
/// `async` so Tauri runs it on the blocking pool: downloading and waiting on an
/// elevated installer takes minutes and must not freeze the window.
#[tauri::command]
async fn install_dependencies() -> Result<Vec<Outcome>, Error> {
    if cfg!(windows) {
        Ok(reka_backend::install::install_all())
    } else {
        // Order matters: Rosetta translates the code Wine needs to run.
        let mut out = Vec::new();
        if reka_backend::compat::apple_silicon() {
            out.push(reka_backend::install::install_rosetta());
        }
        out.push(reka_backend::install::install_wine());
        Ok(out)
    }
}

/// What this Mac needs to run a Windows game, and whether it can yet.
#[tauri::command]
fn compat_status() -> Result<reka_backend::compat::Compat, Error> {
    Ok(reka_backend::compat::status())
}

/// One page of the catalog, most popular first.
#[tauri::command]
async fn catalog_page(offset: usize, limit: usize) -> Result<Catalog, Error> {
    reka_backend::catalog::page(offset, limit)
}

/// Title and category search across the whole index.
#[tauri::command]
async fn catalog_search(
    query: String,
    offset: Option<usize>,
    limit: usize,
) -> Result<Catalog, Error> {
    reka_backend::catalog::search(&query, offset.unwrap_or(0), limit)
}

/// A category row for the homepage.
#[tauri::command]
async fn catalog_category(category: String, limit: usize) -> Result<Catalog, Error> {
    reka_backend::catalog::by_category(&category, limit)
}

/// Art for a Steam app: "header" (card), "hero" (wide backdrop) or "logo"
/// (transparent overlay). Keyed on appId so a card can never show another
/// game's artwork.
#[tauri::command]
async fn catalog_cover(
    app_id: u64,
    title: Option<String>,
    kind: Option<String>,
) -> Result<Option<String>, Error> {
    use reka_backend::catalog::Art;
    let art = match kind.as_deref() {
        Some("hero") => Art::Hero,
        Some("logo") => Art::Logo,
        Some("header") | None => Art::Header,
        Some(other) => {
            return Err(Error::new(
                reka_backend::Code::InvalidInput,
                format!("Unknown art kind {other}."),
            ))
        }
    };
    // No appId. Try our own game index first: its titles are the ones a folder
    // was named from, it needs no network, and a decorated name still matches.
    // Only then the official Steam store search, once per title (disk-cached,
    // exact match only). Kept in this order deliberately, and short-circuited:
    // `or()` would evaluate the Steam call even on an index hit.
    //
    // All of it blocks: the index read can wait on a 60 second fetch, and every
    // card calls this. On the async runtime, a Library with more cards than
    // CPU cores would park every runtime thread and stall the app.
    off_runtime("art", move || {
        let resolved = if app_id == 0 {
            match title.as_deref().map(str::trim) {
                Some(t) if !t.is_empty() => match reka_backend::catalog::app_id_for_folder(t) {
                    Some(id) => id,
                    None => reka_backend::steam::resolve_title(t)?.unwrap_or(0),
                },
                _ => 0,
            }
        } else {
            app_id
        };
        reka_backend::catalog::cover(resolved, art)
    })
    .await
}

/// Run blocking work on Tauri's blocking pool. An `async` command still runs
/// on the async runtime, so file reads, network calls and lock waits inside it
/// hold a runtime thread until they finish. `what` names the work in the error.
async fn off_runtime<T: Send + 'static>(
    what: &'static str,
    work: impl FnOnce() -> Result<T, Error> + Send + 'static,
) -> Result<T, Error> {
    tauri::async_runtime::spawn_blocking(work)
        .await
        .map_err(|e| {
            Error::new(
                reka_backend::Code::Internal,
                format!("The {what} worker stopped."),
            )
            .with_detail(e.to_string())
        })?
}

/// Drop the cached index so the next read refetches it.
#[tauri::command]
async fn catalog_refresh() -> Result<(), Error> {
    reka_backend::catalog::refresh()
}

/// One game's detail page. Ratings and the verified badge are optional inside.
#[tauri::command]
async fn game_detail(id: String) -> Result<reka_backend::detail::Detail, Error> {
    reka_backend::detail::detail(&id)
}

/// Download a game. A BuzzHeavier share link is resolved to a fresh file URL
/// here; if its bot check blocks the plain request, a hidden webview gets it.
#[tauri::command]
async fn download_game(
    app: tauri::AppHandle,
    id: String,
    folder: String,
    progress: tauri::ipc::Channel<Progress>,
) -> Result<Receipt, Error> {
    let cancel = download::register(&id);
    let key = id.clone();
    let result = tauri::async_runtime::spawn_blocking(move || {
        let stop = cancel.clone();
        let out = download::download(
            &id,
            &folder,
            cancel,
            |update| {
                let _ = progress.send(update);
            },
            |page| provider_window::file_url(&app, page, &stop),
        );
        download::unregister(&id);
        out
    })
    .await
    .map_err(|error| {
        Error::new(reka_backend::Code::Internal, "The download worker stopped.")
            .with_detail(error.to_string())
    })?;
    download::unregister(&key);
    result
}

/// Scan an installed game folder for an OnlineFix and its exe.
#[tauri::command]
async fn scan_game(folder: String) -> Result<Option<reka_backend::onlinefix::OnlineFix>, Error> {
    reka_backend::onlinefix::scan(std::path::Path::new(&folder))
}

/// Scan library roots for installed games (sidecar or exe heuristic).
/// Folders the index recognises come back with their Steam app id, so the
/// Library can fetch cover art for a game Reka never downloaded.
#[tauri::command]
async fn scan_library(
    roots: Vec<String>,
) -> Result<Vec<reka_backend::installed::Installed>, Error> {
    // Off the runtime: walking folders and building the title table both block.
    off_runtime("library scan", move || {
        let mut out = Vec::new();
        for r in roots {
            let found = reka_backend::installed::scan_root(std::path::Path::new(&r))?;
            for g in found {
                if !out
                    .iter()
                    .any(|x: &reka_backend::installed::Installed| x.folder == g.folder)
                {
                    out.push(g);
                }
            }
        }
        reka_backend::installed::enrich(&mut out);
        Ok(out)
    })
    .await
}

/// Add one existing game folder to the library (writes its sidecar).
#[tauri::command]
async fn import_folder(
    folder: String,
    title: Option<String>,
) -> Result<reka_backend::installed::Installed, Error> {
    off_runtime("import", move || {
        let mut added = reka_backend::installed::add_folder(
            std::path::Path::new(&folder),
            title.as_deref().unwrap_or(""),
        )?;
        reka_backend::installed::enrich(std::slice::from_mut(&mut added));
        Ok(added)
    })
    .await
}

/// Delete one installed game folder from disk (Library uninstall).
/// Resolves true on success: the IPC contract needs a value, `Ok(())`
/// arrives as null and the boundary reports a broken response.
#[tauri::command]
async fn uninstall_game(folder: String, library: Option<String>) -> Result<bool, Error> {
    off_runtime("uninstall", move || {
        reka_backend::installed::uninstall(
            std::path::Path::new(&folder),
            library.as_deref().map(std::path::Path::new),
        )?;
        Ok(true)
    })
    .await
}

/// Ask Steam (not Reka) to launch one of its own games. The URI is
/// re-validated against the rungameid shape here, at the command boundary,
/// regardless of what reached the frontend.
#[tauri::command]
fn play_steam_uri(uri: String) -> Result<bool, Error> {
    reka_backend::launch::play_steam(&uri)?;
    Ok(true)
}

/// Fully-installed Steam games on this machine, launchable via steam://.
#[tauri::command]
async fn import_steam() -> Result<Vec<reka_backend::steam_import::SteamGame>, Error> {
    reka_backend::steam_import::scan()
}

/// The macOS Windows-engine status: is Wine installed, which version, and
/// the exact install command when it is missing.
#[tauri::command]
fn engine_status() -> reka_backend::engine::Engine {
    reka_backend::engine::status()
}

/// Is the Steam client running? Online-fix multiplayer needs it.
#[tauri::command]
fn steam_status() -> bool {
    reka_backend::launch::steam_running()
}

/// Start the Steam client through its own URI handler, so an online-fix game
/// can authenticate. The UI calls this from the Steam-not-running dialog; it
/// does not relaunch the game, matching Ascendara (the user presses Play
/// again once Steam is up).
#[tauri::command]
fn start_steam() -> Result<bool, Error> {
    reka_backend::launch::start_steam()?;
    Ok(true)
}

/// Launch an installed game. Windows spawns it; macOS returns an honest
/// unsupported-platform error until the Wine engine phase ships.
#[tauri::command]
async fn play_game(
    folder: String,
    title: String,
) -> Result<reka_backend::launch::PlayReport, Error> {
    tauri::async_runtime::spawn_blocking(move || {
        reka_backend::launch::play(std::path::Path::new(&folder), &title)
    })
    .await
    .map_err(|e| {
        Error::new(reka_backend::Code::Internal, "The launch worker stopped.")
            .with_detail(e.to_string())
    })?
}

/// Ask a running download to stop. Resolves false when nothing with that id
/// is transferring; the transfer itself ends with the `cancelled` code and
/// cleans up its partial file.
#[tauri::command]
fn cancel_download(id: String) -> Result<bool, Error> {
    Ok(download::cancel(&id))
}

/// Add or remove the library folder as a Windows Defender exclusion.
///
/// `async` because it waits on the UAC prompt.
#[tauri::command]
async fn set_folder_exclusion(folder: String, exclude: bool) -> Result<(), Error> {
    reka_backend::defender::set_exclusion(&folder, exclude)
}

/// Is the library folder already excluded, for example by the user in Windows
/// Security? Returns the exclusion that covers it, or `None`.
///
/// `async` because reading the list waits on the UAC prompt.
#[tauri::command]
async fn check_folder_exclusion(folder: String) -> Result<Option<String>, Error> {
    reka_backend::defender::check_exclusion(&folder)
}

/// Sign in with Reka Bytes in the browser. Waits for the browser to come
/// back, so it is `async`.
#[tauri::command]
async fn account_sign_in() -> Result<reka_backend::account::Me, Error> {
    reka_backend::account::sign_in()
}

/// Stop a sign-in that is waiting for the browser.
#[tauri::command]
fn account_cancel_sign_in() -> Result<(), Error> {
    reka_backend::account::cancel_sign_in();
    Ok(())
}

/// What to show at launch: the tabs, the sign-in screen or the key screen.
/// Also the signed-in account for the Account page.
#[tauri::command]
async fn account_gate() -> Result<reka_backend::account::Gate, Error> {
    Ok(reka_backend::account::gate())
}

/// Redeem an activation key for the signed-in account.
#[tauri::command]
async fn account_activate(key: String) -> Result<reka_backend::account::Me, Error> {
    reka_backend::account::activate(&key)
}

#[tauri::command]
async fn account_sign_out() -> Result<(), Error> {
    reka_backend::account::sign_out()
}

/// A newer Reka release, or null when this is the latest.
#[tauri::command]
async fn update_check(app: tauri::AppHandle) -> Result<Option<updater::UpdateInfo>, Error> {
    updater::check(&app).await
}

/// Install the newer release and restart into it. Returns false when there
/// was nothing to install.
#[tauri::command]
async fn update_install(app: tauri::AppHandle) -> Result<bool, Error> {
    updater::install(&app).await
}

/// Install one runtime by key, for a retry after a failure.
#[tauri::command]
async fn install_one(key: String) -> Result<Outcome, Error> {
    if cfg!(windows) {
        let runtime = runtimes::find(&key).ok_or_else(|| {
            Error::new(
                reka_backend::Code::InvalidInput,
                format!("Reka does not know a runtime called {key}."),
            )
        })?;
        Ok(reka_backend::install::install_runtime(runtime))
    } else if key == "rosetta" {
        Ok(reka_backend::install::install_rosetta())
    } else if key == "wine" {
        Ok(reka_backend::install::install_wine())
    } else {
        Err(Error::new(
            reka_backend::Code::InvalidInput,
            format!("{key} is not installed on this platform."),
        ))
    }
}

pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .invoke_handler(tauri::generate_handler![
            app_status,
            platform_info,
            suggested_locations,
            check_folder,
            dependency_report,
            install_dependencies,
            install_one,
            set_folder_exclusion,
            check_folder_exclusion,
            account_sign_in,
            account_cancel_sign_in,
            account_gate,
            account_activate,
            account_sign_out,
            update_check,
            update_install,
            compat_status,
            catalog_page,
            catalog_search,
            catalog_category,
            catalog_cover,
            catalog_refresh,
            game_detail,
            download_game,
            cancel_download,
            scan_game,
            scan_library,
            import_folder,
            uninstall_game,
            import_steam,
            play_steam_uri,
            engine_status,
            steam_status,
            start_steam,
            play_game
        ])
        .run(tauri::generate_context!())
        .expect("failed to start Reka Gaming");
}
