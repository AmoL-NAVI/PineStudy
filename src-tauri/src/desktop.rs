use crate::{
    focus::{Action, Clock},
    memory::Grade,
    persistence,
    service::Service,
};
use anyhow::{anyhow, ensure, Result};
use rusqlite::OptionalExtension;
use serde_json::{json, Value};
use std::{
    path::PathBuf,
    sync::{Mutex, MutexGuard},
    time::Duration,
};
use tauri::{
    menu::{Menu, MenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    AppHandle, Emitter, Manager, PhysicalPosition, WebviewWindow,
};

#[path = "windows.rs"]
mod windows;
pub(crate) use windows::clamp;
use windows::*;
type Pending = Mutex<Option<crate::native::Batch>>;
#[derive(serde::Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
enum Request {
    Browse {
        deck: i64,
        query: String,
        filter: String,
        page: i64,
    },
    Detail {
        id: i64,
    },
    Stats {
        deck: i64,
    },
    Change {
        action: crate::catalog::Action,
    },
    Export {
        deck: i64,
        native: bool,
    },
    Render {
        id: i64,
        draft: crate::native::Draft,
        #[serde(default)]
        uploads: crate::native::Uploads,
    },
    Inspect,
    Cancel,
    Commit {
        digest: String,
        plan: String,
    },
    Queue {
        deck: i64,
        skip: Vec<i64>,
        study: bool,
    },
}
#[cfg(feature = "probe")]
static READ_NATIVE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
fn choose(w: &WebviewWindow, scene: bool) -> Result<Option<PathBuf>> {
    #[cfg(feature = "probe")]
    if scene && std::env::args().any(|a| a == "--scenes") {
        use std::sync::atomic::{AtomicUsize, Ordering};
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let files = [
            ".measure/fixture.pinescene",
            "海崖灯塔-PixMint动态模型.zip",
            "雪夜书车-PixMint动态模型.zip",
            "春町驿-原创樱花车站-PixMint4.0.zip",
        ];
        return Ok(Some(
            std::env::current_dir()?.join(files[NEXT.fetch_add(1, Ordering::SeqCst) % files.len()]),
        ));
    }
    #[cfg(feature = "probe")]
    if std::env::args().any(|a| a == "--memory") {
        if READ_NATIVE.swap(false, std::sync::atomic::Ordering::SeqCst) {
            let path = std::fs::read_dir(directory(w.app_handle())?)?
                .flatten()
                .map(|e| e.path())
                .find(|p| p.extension().is_some_and(|x| x == "pinecards"))
                .ok_or_else(|| anyhow!("原生导出文件缺失"))?;
            return Ok(Some(path));
        }
        return Ok(Some(
            std::env::current_dir()?.join("test-assets/CS408-Past-Exams-Full-Guide-20261109.apkg"),
        ));
    }
    use windows_sys::Win32::UI::Controls::Dialogs::*;
    let mut path = vec![0u16; 32768];
    let filter: Vec<_> = if scene {
        "松灯场景包\0*.pinescene;*.zip\0\0"
    } else {
        "松灯或 Anki 卡包\0*.pinecards;*.apkg\0松灯原生卡包\0*.pinecards\0Anki 卡包\0*.apkg\0\0"
    }
    .encode_utf16()
    .collect();
    let mut picker = OPENFILENAMEW {
        lStructSize: std::mem::size_of::<OPENFILENAMEW>() as u32,
        hwndOwner: w.hwnd()?.0 as _,
        lpstrFile: path.as_mut_ptr(),
        nMaxFile: path.len() as u32,
        lpstrFilter: filter.as_ptr(),
        Flags: OFN_FILEMUSTEXIST
            | OFN_PATHMUSTEXIST
            | OFN_NOCHANGEDIR
            | OFN_DONTADDTORECENT
            | OFN_HIDEREADONLY,
        ..Default::default()
    };
    if unsafe { GetOpenFileNameW(&mut picker) } == 0 {
        ensure!(unsafe { CommDlgExtendedError() } == 0, "无法打开文件选择器");
        return Ok(None);
    }
    Ok(Some(
        String::from_utf16(&path[..path.iter().position(|x| *x == 0).unwrap_or(0)])?.into(),
    ))
}
fn dispatch(w: WebviewWindow, request: Request) -> Result<Value> {
    ensure!(w.label() == "main", "请在主窗口使用记忆中心");
    let app = w.app_handle();
    let pending = || {
        app.state::<Pending>()
            .inner()
            .try_lock()
            .map_err(|_| anyhow!("已有导入任务"))
    };
    match request {
        Request::Browse {
            deck,
            query,
            filter,
            page,
        } => crate::catalog::browse(&lock(app)?.db, Clock::now(), deck, &query, &filter, page),
        Request::Detail { id } => crate::catalog::detail(&lock(app)?.db, id),
        Request::Stats { deck } => crate::catalog::stats(&lock(app)?.db, deck, Clock::now()),
        Request::Change { action } => {
            let result = crate::catalog::change(&mut lock(app)?.db, Clock::now(), action)?;
            sync(app)?;
            Ok(result)
        }
        Request::Render { id, draft, uploads } => {
            crate::native::render_edit(&lock(app)?.db, id, draft, uploads)
        }
        Request::Export { deck, native } => {
            let path = directory(app)?;
            let db = rusqlite::Connection::open_with_flags(
                path.join("study.db"),
                rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY,
            )?;
            if native {
                crate::native::exchange::write(&db, deck, &path, Clock::now().utc)
            } else {
                crate::anki::export::write(&db, deck, &path, Clock::now().utc)
            }
        }
        Request::Inspect => {
            let mut slot = pending()?;
            *slot = None;
            let Some(path) = choose(&w, false)? else {
                return Ok(Value::Null);
            };
            let package = if path
                .extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("pinecards"))
            {
                crate::native::exchange::inspect(&path)?
            } else {
                crate::anki::inspect(&path)?
            };
            let report = package.preview(&lock(app)?.db)?;
            *slot = Some(package);
            Ok(report)
        }
        Request::Cancel => {
            *pending()? = None;
            Ok(Value::Null)
        }
        Request::Commit { digest, plan } => {
            let mut slot = pending()?;
            let package = slot.as_ref().ok_or_else(|| anyhow!("请重新预览"))?;
            ensure!(package.digest == digest, "预览已变化");
            let report = package.commit_checked(&mut lock(app)?.db, Clock::now().utc, &plan)?;
            *slot = None;
            Ok(report)
        }
        Request::Queue { deck, skip, study } => {
            crate::queue::dashboard(&lock(app)?.db, Clock::now(), deck, &skip, study)
        }
    }
}
#[tauri::command]
async fn library(window: WebviewWindow, request: Request) -> Reply<Value> {
    tauri::async_runtime::spawn_blocking(move || dispatch(window, request))
        .await
        .map_err(|e| e.to_string())?
        .map_err(|e| format!("{e:#}"))
}
type Scenes = Mutex<crate::scenes::SceneCatalog>;
fn scenes(app: &AppHandle) -> Result<MutexGuard<'_, crate::scenes::SceneCatalog>> {
    app.state::<Scenes>()
        .inner()
        .lock()
        .map_err(|_| anyhow!("场景库不可用"))
}
#[tauri::command]
async fn import_scene(window: WebviewWindow) -> Reply<Option<crate::scenes::Scene>> {
    tauri::async_runtime::spawn_blocking(move || -> Result<_> {
        ensure!(window.label() == "main", "仅主窗可导入场景");
        let Some(path) = choose(&window, true)? else {
            return Ok(None);
        };
        let installed = scenes(window.app_handle())?.install(&path)?;
        window.app_handle().emit("study-scene", &installed)?;
        Ok(Some(installed))
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(|e| format!("{e:#}"))
}
#[tauri::command]
async fn scene_asset(app: AppHandle, id: String, motion: bool) -> Reply<tauri::ipc::Response> {
    tauri::async_runtime::spawn_blocking(move || {
        scenes(&app)?
            .asset(&id, motion)
            .map(tauri::ipc::Response::new)
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(msg)
}
type Store = Mutex<Service>;
type Reply<T> = std::result::Result<T, String>;
#[tauri::command]
fn study(window: WebviewWindow, request: crate::study::Request) -> Reply<Value> {
    if window.label() != "main" {
        return Err("请在主窗口使用学习记录".into());
    }
    let mut service = lock(window.app_handle()).map_err(msg)?;
    crate::study::run(&mut service.db, request).map_err(msg)
}
fn msg(e: anyhow::Error) -> String {
    e.to_string()
}
fn lock(app: &AppHandle) -> Result<MutexGuard<'_, Service>> {
    app.try_state::<Store>()
        .ok_or_else(|| anyhow!("学习服务尚未就绪"))?
        .inner()
        .lock()
        .map_err(|_| anyhow!("数据库服务异常，请重启"))
}
fn window(app: &AppHandle, label: &str) -> Result<WebviewWindow> {
    app.get_webview_window(label)
        .ok_or_else(|| anyhow!("窗口未就绪"))
}
fn directory(app: &AppHandle) -> Result<PathBuf> {
    if cfg!(feature = "probe") {
        return Ok(std::env::current_dir()?
            .join(".measure")
            .join(std::process::id().to_string()));
    }
    Ok(app.path().app_local_data_dir()?)
}
fn snapshot(app: &AppHandle) -> Result<Value> {
    let mut s = lock(app)?;
    let now = Clock::now();
    s.tick(now, false)?;
    let mut view = serde_json::to_value(s.view(now)?)?;
    view["page"] = json!(page(app));
    Ok(view)
}
fn sync(app: &AppHandle) -> Result<()> {
    app.emit("study-state", snapshot(app)?)?;
    Ok(())
}
#[tauri::command]
fn read_state(window: WebviewWindow) -> Reply<Value> {
    (|| -> Result<Value> {
        let mut data = snapshot(window.app_handle())?;
        let catalog = scenes(window.app_handle())?;
        data["catalog"] = json!(catalog.list());
        data["skipped"] = json!(catalog.skipped);
        data["visible"] = json!(window.is_visible()? && !window.is_minimized()?);
        Ok(data)
    })()
    .map_err(msg)
}
#[tauri::command]
fn focus_action(app: AppHandle, revision: i64, action: Action) -> Reply<()> {
    let res = (|| -> Result<()> {
        if let Action::Set { settings } = &action {
            let id = &settings.scene;
            if id != "lamplight" && lock(&app)?.desk.settings.scene != *id {
                ensure!(scenes(&app)?.get(id).is_some(), "该场景不可用");
            }
        }
        lock(&app)?.act(revision, action, Clock::now())
    })();
    let refresh = sync(&app);
    res.and(refresh).map_err(msg)
}
#[tauri::command]
fn review(window: WebviewWindow, grade: Grade) -> Reply<()> {
    if window.label() != "main" {
        return Err("请在主窗口复习".into());
    }
    let app = window.app_handle();
    let res = lock(app).and_then(|mut s| s.grade(grade, Clock::now()));
    let refresh = sync(app);
    res.and(refresh).map_err(msg)
}
#[tauri::command]
fn backup(window: WebviewWindow) -> Reply<String> {
    (|| -> Result<String> {
        ensure!(window.label() == "main", "请在主窗口备份");
        let app = window.app_handle();
        let mut s = lock(app)?;
        let now = Clock::now();
        s.tick(now, true)?;
        let file = directory(app)?.join(format!("backup-{}.db", now.utc));
        persistence::backup(&s.db, &file)?;
        Ok(file.to_string_lossy().into_owned())
    })()
    .map_err(msg)
}

fn quit(app: &AppHandle) -> Result<()> {
    remember(app)?;
    lock(app)?.pause_on_exit()?;
    app.exit(0);
    Ok(())
}
#[tauri::command]
fn move_mini(window: WebviewWindow, dx: i32, dy: i32) -> Reply<()> {
    (|| -> Result<()> {
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            SetWindowPos, SWP_NOACTIVATE, SWP_NOSIZE, SWP_NOZORDER,
        };
        ensure!(
            window.label() == "mini" && dx.unsigned_abs() <= 16384 && dy.unsigned_abs() <= 16384,
            "无效的移动请求"
        );
        if lock(window.app_handle())?.desk.settings.locked || !window.is_visible()? {
            return Ok(());
        }
        let pos = window.outer_position()?;
        let size = window.outer_size()?;
        let (width, height) = (size.width as i32, size.height as i32);
        let (x, y) = (pos.x.saturating_add(dx), pos.y.saturating_add(dy));
        let target = window
            .monitor_from_point(x as f64 + width as f64 / 2., y as f64 + height as f64 / 2.)?
            .or(window.current_monitor()?);
        if let Some(m) = target {
            let a = m.work_area();
            // Only clamp at the outer desktop edge. Adjacent displays must be reachable.
            let inside = window.monitor_from_point(x as f64, y as f64)?.is_some()
                && window
                    .monitor_from_point(
                        x as f64 + width as f64 - 1.,
                        y as f64 + height as f64 - 1.,
                    )?
                    .is_some();
            let (left, top) = if inside && window.available_monitors()?.len() > 1 {
                (x, y)
            } else {
                clamp(
                    Some((x, y)),
                    (
                        a.position.x,
                        a.position.y,
                        a.size.width as i32,
                        a.size.height as i32,
                    ),
                    (width, height),
                )
            };
            let ok = unsafe {
                SetWindowPos(
                    window.hwnd()?.0 as _,
                    std::ptr::null_mut(),
                    left,
                    top,
                    0,
                    0,
                    SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
                )
            };
            ensure!(ok != 0, "无法移动桌面窗口");
        }
        Ok(())
    })()
    .map_err(msg)
}
#[tauri::command]
async fn desktop_action(window: WebviewWindow, action: String) -> Reply<()> {
    tauri::async_runtime::spawn_blocking(move || {
        let app = window.app_handle();
        (|| -> Result<()> {
            match action.as_str() {
                "main" | "mini" | "tray" => switch(app, &action)?,
                "minimize" => window.minimize()?,
                "maximize" if window.label() == "main" => {
                    if window.is_maximized()? {
                        window.unmaximize()?
                    } else {
                        window.maximize()?
                    }
                }
                "drag" => {
                    if window.label() == "main" || !lock(app)?.desk.settings.locked {
                        window.start_dragging()?;
                    }
                }
                "place" if window.label() == "mini" && window.is_visible()? => {
                    remember(app)?;
                    prepare_mini(app)?;
                    remember(app)?;
                }
                "adjust" => {
                    if app
                        .get_webview_window("mini")
                        .is_some_and(|w| w.is_visible().unwrap_or(false))
                    {
                        remember(app)?;
                        prepare_mini(app)?;
                    }
                }
                "quit" => quit(app)?,
                _ => anyhow::bail!("未知窗口操作"),
            }
            Ok(())
        })()
        .map_err(msg)
    })
    .await
    .map_err(|e| e.to_string())?
}

fn tray(app: &AppHandle) -> tauri::Result<()> {
    let open = MenuItem::with_id(app, "main", "打开松灯自习室", true, None::<&str>)?;
    let small = MenuItem::with_id(app, "mini", "桌面模式", true, None::<&str>)?;
    let exit = MenuItem::with_id(app, "quit", "保存并退出", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&open, &small, &exit])?;
    TrayIconBuilder::with_id("study")
        .tooltip("松灯自习室")
        .menu(&menu)
        .icon(app.default_window_icon().unwrap().clone())
        .show_menu_on_left_click(false)
        .on_menu_event(|app, e| {
            let id = e.id().as_ref();
            request(app, id);
        })
        .on_tray_icon_event(|icon, e| {
            if matches!(
                e,
                TrayIconEvent::Click {
                    button: MouseButton::Left,
                    button_state: MouseButtonState::Up,
                    ..
                }
            ) {
                request(icon.app_handle(), "main");
            }
        })
        .build(app)?;
    Ok(())
}
fn heartbeat(app: AppHandle) {
    std::thread::spawn(move || loop {
        std::thread::sleep(Duration::from_secs(1));
        let result = (|| -> Result<()> {
            let (changed, running) = {
                let mut s = lock(&app)?;
                let now = Clock::now();
                let changed = s.tick(now, false)?;
                (
                    changed,
                    s.desk
                        .current
                        .as_ref()
                        .filter(|c| c.running)
                        .map(|c| (s.desk.revision, c.elapsed, now.utc)),
                )
            };
            if let Some(label) = maintain(&app)? {
                if changed {
                    sync(&app)?;
                } else if let Some(data) = running {
                    app.emit_to(label, "study-time", data)?;
                }
            }
            Ok(())
        })();
        if let Err(e) = result {
            let _ = app.emit("study-error", e.to_string());
        }
    });
}
#[cfg(feature = "probe")]
#[path = "probe.rs"]
mod probe;

pub fn run() {
    let builder = tauri::Builder::default();
    #[cfg(not(feature = "probe"))]
    let builder = builder.plugin(tauri_plugin_single_instance::init(|app, _, _| {
        request(app, "main");
    }));

    let builder = builder.invoke_handler(tauri::generate_handler![
        library,
        page_changed,
        study,
        import_scene,
        scene_asset,
        read_state,
        focus_action,
        review,
        backup,
        move_mini,
        desktop_action
    ]);

    let result = builder
        .setup(|app| {
            let handle = app.handle();
            let dir = directory(handle)?;
            if cfg!(feature = "probe") && dir.exists() {
                return Err("测试目录已存在，请重新启动测试".into());
            }
            std::fs::create_dir_all(&dir)?;
            #[cfg(feature = "probe")]
            if std::env::args().nth(1).as_deref() == Some("--study-reopen") {
                probe::copy_study_fixture(&dir)?;
            }
            #[cfg(feature = "probe")]
            if std::env::args().nth(1).as_deref() == Some("--subjects-reopen") {
                probe::copy_subject_fixture(&dir)?;
            }
            let mut db = persistence::open(&dir.join("study.db"))?;
            #[cfg(feature = "probe")]
            if std::env::args().nth(1).as_deref() == Some("--retired-scene") {
                // Probe only, with the new PID-scoped test database.
                db.execute(
                    "UPDATE workspace SET state=json_set(state,'$.settings.scene','quiet')",
                    [],
                )?;
            }
            if std::env::args().any(|s| s == "--restore") {
                persistence::restore(
                    &mut db,
                    &dir.join("restore.db"),
                    &dir.join(format!("before-restore-{}.db", Clock::now().utc)),
                )?;
            }
            app.manage(Pending::default());
            app.manage(Mutex::new(Service::boot(db, Clock::now())?));
            app.manage(Desktop::default());
            app.manage(Mutex::new(crate::scenes::SceneCatalog::open(&dir)));
            tray(handle)?;
            let main = create(handle, "main")?;
            initial_main(&main)?;
            main.show()?;
            visibility(&main, true)?;
            heartbeat(handle.clone());
            #[cfg(feature = "probe")]
            probe::start(handle.clone());
            Ok(())
        })
        .on_window_event(|w, event| match event {
            tauri::WindowEvent::CloseRequested { api, .. } => {
                api.prevent_close();
                request(w.app_handle(), "tray");
            }
            tauri::WindowEvent::ScaleFactorChanged { .. } if w.label() == "mini" => {
                let app = w.app_handle().clone();
                tauri::async_runtime::spawn_blocking(move || {
                    if app
                        .get_webview_window("mini")
                        .is_some_and(|v| v.is_visible().unwrap_or(false))
                    {
                        let _ = remember(&app).and_then(|_| prepare_mini(&app));
                    }
                });
            }
            tauri::WindowEvent::Resized(_) => {
                if let Some(view) = w.app_handle().get_webview_window(w.label()) {
                    let _ = visibility(
                        &view,
                        w.is_visible().unwrap_or(false) && !w.is_minimized().unwrap_or(false),
                    );
                }
            }
            _ => {}
        })
        .build(tauri::generate_context!());
    let result = result.map(|app| {
        app.run(|_, event| {
            if let tauri::RunEvent::ExitRequested {
                api, code: None, ..
            } = event
            {
                api.prevent_exit();
            }
        })
    });
    if let Err(e) = result {
        let error: Vec<u16> = format!("松灯启动失败，请保留数据并检查版本。\n{e}\0")
            .encode_utf16()
            .collect();
        unsafe {
            windows_sys::Win32::UI::WindowsAndMessaging::MessageBoxW(
                std::ptr::null_mut(),
                error.as_ptr(),
                std::ptr::null(),
                16,
            );
        }
    }
}
