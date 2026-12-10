//! The Tauri window.
//!
//! One command, `call`, and one event, `atlas`. The command is async, so nothing the UI asks
//! for runs on the thread that draws the window (`scripts/ui-gate.sh` checks that every command
//! in this crate is). The core is opened before the window is shown, which reads two small files
//! and waits on no device: the first paint already has the last known inventory.

use serde_json::Value;
use tauri::{Emitter, Manager, RunEvent};

use crate::core::{Core, Mode, Options};
use crate::paths::Dirs;

/// The event every update is sent on.
pub const UPDATE_EVENT: &str = "atlas";

#[tauri::command]
async fn call(
    core: tauri::State<'_, Core>,
    name: String,
    args: Option<Value>,
) -> Result<Value, String> {
    let core = core.inner().clone();
    crate::call::call(&core, &name, args.unwrap_or(Value::Null))
        .await
        .map_err(|error| error.0)
}

/// The mode and directories this process runs with.
///
/// `ATLAS_SIM` (any value) asks for the simulated devices, in a build that has them. The
/// simulated mode never uses a person's real files: without `ATLAS_DATA_DIR` it keeps its own
/// under the temp directory.
#[must_use]
pub fn options_from_env() -> Options {
    let wants_sim = std::env::var_os("ATLAS_SIM").is_some_and(|value| !value.is_empty());
    if wants_sim && cfg!(feature = "sim") {
        let dirs = match std::env::var_os("ATLAS_DATA_DIR").filter(|value| !value.is_empty()) {
            Some(root) => Dirs::under(root),
            None => {
                Dirs::under(std::env::temp_dir().join(format!("atlas-sim-{}", std::process::id())))
            }
        };
        let mut options = Options::new(Some(dirs), Mode::Sim);
        // `ATLAS_SIM=empty` is the world with nothing plugged in; any other value is the demo.
        options.scene = std::env::var("ATLAS_SIM").unwrap_or_default();
        return options;
    }
    if wants_sim {
        eprintln!(
            "atlas: ATLAS_SIM is set, but this build has no simulated devices (feature `sim`)"
        );
    }
    Options::new(Dirs::from_env(), Mode::Real)
}

/// Opens the window and runs until it closes. A second start on the same files brings the running app's window to
/// the front and ends (see `instance`).
pub fn run() {
    let options = options_from_env();
    let listener = match options
        .dirs
        .as_ref()
        .map(|dirs| crate::instance::claim(&dirs.data))
    {
        Some(crate::instance::Claim::Running) => {
            crate::exit::note(
                "Atlas already runs on these files; its window was brought to the front",
            );
            crate::exit::say("Atlas already runs on these files");
            std::process::exit(0);
        }
        Some(crate::instance::Claim::First(listener)) => Some(listener),
        Some(crate::instance::Claim::Unguarded(why)) => {
            eprintln!("atlas: running without the one-app guard: {why}");
            None
        }
        None => None,
    };
    // Removed when the app ends cleanly; one left by a crash is taken over by the next start.
    let claimed = listener
        .as_ref()
        .map(|listener| listener.path().to_path_buf());
    let app = tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .setup(move |app| {
            let core = tauri::async_runtime::block_on(Core::open(options));
            let mut updates = core.subscribe();
            let handle = app.handle().clone();
            let follower = core.clone();
            tauri::async_runtime::spawn(async move {
                loop {
                    match updates.recv().await {
                        Ok(update) => {
                            let _ = handle.emit(UPDATE_EVENT, &update);
                        }
                        // Fell behind: send every topic's current value again.
                        Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => {
                            for (topic, data) in follower.topics() {
                                let _ =
                                    handle.emit(UPDATE_EVENT, &crate::view::Update { topic, data });
                            }
                        }
                        Err(tokio::sync::broadcast::error::RecvError::Closed) => return,
                    }
                }
            });
            core.boards()
                .set_picker(std::sync::Arc::new(Dialog(app.handle().clone())));
            core.set_opener(std::sync::Arc::new(SystemOpener));
            core.set_window_launcher(std::sync::Arc::new(TauriWindowLauncher(
                app.handle().clone(),
            )));
            open_main(app)?;
            if let Some(listener) = listener {
                let handle = app.handle().clone();
                listener.serve(move || {
                    let shown = handle.clone();
                    let _ = handle.run_on_main_thread(move || {
                        if let Some(main) = shown.get_webview_window(MAIN) {
                            let _ = main.unminimize();
                            let _ = main.show();
                            let _ = main.set_focus();
                        }
                    });
                });
            }
            app.manage(core);
            #[cfg(unix)]
            {
                let handle = app.handle().clone();
                crate::exit::on_signals(move |code| handle.exit(code));
            }
            Ok(())
        })
        .on_page_load(|webview, payload| {
            // With the simulated devices, `ATLAS_OPEN_HASH` opens the window on one screen
            // (`#/settings`): how a picture of each screen is taken in the real window.
            if cfg!(feature = "sim")
                && payload.event() == tauri::webview::PageLoadEvent::Finished
                && let Some(hash) = std::env::var("ATLAS_OPEN_HASH")
                    .ok()
                    .filter(|hash| hash.starts_with("#/"))
                && let Ok(hash) = serde_json::to_string(&hash)
            {
                let _ = webview.eval(format!("location.hash = {hash}"));
            }
        })
        .invoke_handler(tauri::generate_handler![call])
        .build(tauri::generate_context!());
    let app = match app {
        Ok(app) => app,
        Err(error) => {
            crate::exit::note(format!("the window could not be opened: {error}"));
            crate::exit::say("the window could not be opened");
            std::process::exit(1);
        }
    };
    app.run(move |handle, event| {
        // Every later activation (a second launch, or the desktop asking) is a `Ready` again: the window comes to
        // the front (see `open_main`).
        if let RunEvent::Ready = event
            && let Some(main) = handle.get_webview_window(MAIN)
        {
            let _ = main.unminimize();
            let _ = main.set_focus();
        }
        match &event {
            RunEvent::WindowEvent {
                label,
                event: tauri::WindowEvent::CloseRequested { .. },
                ..
            } if label == MAIN => crate::exit::note("the window was closed"),
            RunEvent::ExitRequested { code, .. } => crate::exit::note(code.map_or_else(
                || "the last window closed".to_owned(),
                |code| format!("asked to exit with code {code}"),
            )),
            _ => {}
        }
        if let RunEvent::Exit = event {
            if let Some(claimed) = &claimed {
                let _ = std::fs::remove_file(claimed);
            }
            if let Some(core) = handle.try_state::<Core>() {
                tauri::async_runtime::block_on(core.save_now());
            }
            crate::exit::say("the event loop ended");
        }
    });
}

/// The app's window, `main` in tauri.conf.json.
const MAIN: &str = "main";

/// Builds the app's window from its tauri.conf.json entry, once.
///
/// The entry says `"create": false`, so Tauri does not build it. With `enableGTKAppId` the app is a
/// `GtkApplication` on the session bus, and every later activation of its id fires `activate` in the running app
/// again: a second launch forwards it and exits, and the desktop may ask too (tao 0.38 `connect_activate`). tao makes
/// each one a new start, and Tauri 2.13 runs its setup again on each, building every window of the config list with
/// no check. The second pass ended the app with "Failed to setup app: a webview with label `main` already exists"
/// (2026-12-05: the desktop app died 08:59:51 that way; a second launch on one bus reproduces it). Tauri runs this
/// app's own setup only once (`setup.take()`), so the window is built here.
fn open_main(app: &tauri::App) -> Result<(), Box<dyn std::error::Error>> {
    if app.get_webview_window(MAIN).is_some() {
        return Ok(());
    }
    let config = app
        .config()
        .app
        .windows
        .iter()
        .find(|window| window.label == MAIN)
        .ok_or("tauri.conf.json has no `main` window")?;
    let main = tauri::WebviewWindowBuilder::from_config(app.handle(), config)?.build()?;
    let _ = main.set_icon(tauri::include_image!("icons/icon.png"));
    Ok(())
}

/// The system's file dialog, opened from the core (never from the page: the page gets no file
/// access of its own).
struct Dialog(tauri::AppHandle);

impl crate::board::Picker for Dialog {
    fn pick(&self, title: &str, extensions: &[&str]) -> Option<std::path::PathBuf> {
        use tauri_plugin_dialog::DialogExt;
        let mut builder = self.0.dialog().file().set_title(title);
        if !extensions.is_empty() {
            builder = builder.add_filter(title, extensions);
        }
        builder
            .blocking_pick_file()
            .and_then(|file| file.into_path().ok())
    }

    fn has_native_dialog(&self) -> bool {
        true
    }

    fn pick_save(
        &self,
        title: &str,
        suggested_name: &str,
        extensions: &[&str],
    ) -> Option<std::path::PathBuf> {
        use tauri_plugin_dialog::DialogExt;
        let mut builder = self
            .0
            .dialog()
            .file()
            .set_title(title)
            .set_file_name(suggested_name);
        if !extensions.is_empty() {
            builder = builder.add_filter(title, extensions);
        }
        builder
            .blocking_save_file()
            .and_then(|file| file.into_path().ok())
    }
}

/// The system's own program for a folder or an address, asked from the core (the page gets no
/// such permission of its own).
struct SystemOpener;

impl crate::open::Opener for SystemOpener {
    fn open(&self, target: &str) -> Result<(), String> {
        let opened = if target.starts_with("http://") || target.starts_with("https://") {
            tauri_plugin_opener::open_url(target, None::<&str>)
        } else {
            tauri_plugin_opener::open_path(target, None::<&str>)
        };
        opened.map_err(|error| format!("{target} could not be opened: {error}"))
    }
}

/// Opens a secondary native WebviewWindow inside the Tauri app (e.g. a popped-out terminal).
struct TauriWindowLauncher(tauri::AppHandle);

impl crate::open::WindowLauncher for TauriWindowLauncher {
    fn open_window(&self, label: &str, title: &str, hash: &str) -> Result<bool, String> {
        if let Some(existing) = self.0.get_webview_window(label) {
            let _ = existing.unminimize();
            let _ = existing.set_focus();
            return Ok(true);
        }
        let url_str = format!("index.html{hash}");
        let win = tauri::WebviewWindowBuilder::new(
            &self.0,
            label,
            tauri::WebviewUrl::App(url_str.into()),
        )
        .title(title)
        .decorations(false)
        .inner_size(880.0, 540.0)
        .min_inner_size(560.0, 360.0)
        .build()
        .map_err(|error| format!("could not open window `{label}`: {error}"))?;
        let _ = win.set_icon(tauri::include_image!("icons/icon.png"));
        Ok(true)
    }
}
