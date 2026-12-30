//! Built only with --features probe. No test IPC or eval in the normal binary.
use super::*;
use std::{mem::size_of, sync::mpsc, thread::sleep, time::Instant};
use windows_sys::Win32::{
    Foundation::*,
    System::{Diagnostics::ToolHelp::*, ProcessStatus::*, Threading::*},
    UI::WindowsAndMessaging::*,
};

#[derive(Default)]
struct Sample {
    cpu: f64,
    mib: f64,
    private: f64,
    handles: u32,
    pids: Vec<u32>,
}
fn sample() -> Result<Sample> {
    let mut s = Sample {
        pids: vec![std::process::id()],
        ..Default::default()
    };
    // Read only cumulative CPU and working set of our own process tree.
    unsafe {
        let h = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        ensure!(h != INVALID_HANDLE_VALUE, "process snapshot");
        let mut item = PROCESSENTRY32W::default();
        item.dwSize = size_of::<PROCESSENTRY32W>() as u32;
        let mut pairs = vec![];
        let mut more = Process32FirstW(h, &mut item);
        while more != 0 {
            pairs.push((item.th32ParentProcessID, item.th32ProcessID));
            more = Process32NextW(h, &mut item);
        }
        CloseHandle(h);
        loop {
            let count = s.pids.len();
            for &(parent, id) in &pairs {
                if s.pids.contains(&parent) && !s.pids.contains(&id) {
                    s.pids.push(id);
                }
            }
            if s.pids.len() == count {
                break;
            }
        }
        s.pids.sort();
        for &id in &s.pids {
            let p = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, id);
            ensure!(!p.is_null(), "无法读取进程 {id}");
            let mut m = PROCESS_MEMORY_COUNTERS_EX::default();
            m.cb = size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32;
            let mut t = [FILETIME::default(); 4];
            let mem = K32GetProcessMemoryInfo(p, std::ptr::addr_of_mut!(m).cast(), m.cb);
            let ok = GetProcessTimes(p, &mut t[0], &mut t[1], &mut t[2], &mut t[3]);
            let mut handles = 0;
            let counted = GetProcessHandleCount(p, &mut handles);
            CloseHandle(p);
            ensure!(counted != 0, "无法读取句柄数");
            s.handles += handles;
            ensure!(mem != 0 && ok != 0, "进程计数不可用 {id}");
            s.mib += m.WorkingSetSize as f64 / 1048576.;
            s.private += m.PrivateUsage as f64 / 1048576.;
            for v in &t[2..] {
                s.cpu += (((v.dwHighDateTime as u64) << 32) + v.dwLowDateTime as u64) as f64 / 1e7;
            }
        }
    }
    Ok(s)
}
fn eval(w: &WebviewWindow, js: &str) -> Result<Value> {
    let (send, recv) = mpsc::channel();
    w.eval_with_callback(js, move |out| {
        let _ = send.send(out);
    })?;
    Ok(serde_json::from_str(
        &recv.recv_timeout(Duration::from_secs(6))?,
    )?)
}
fn status(w: &WebviewWindow) -> Result<Value> {
    let dom = eval(
        w,
        r#"(()=>{const root=document.querySelector('.shell,.mini'),c=document.querySelector('canvas');
    return {title:document.title,visible:document.visibilityState,model:c?.parentElement.dataset.mode,frames:Number(c?.dataset.frames||0),
    size:[innerWidth,innerHeight],scene:c?.getAttribute('aria-label'),state:root?{...root.dataset}:null,
    bounds:c?.getBoundingClientRect().toJSON(),body:getComputedStyle(document.body).backgroundColor,
    alpha:c?.getContext('2d').getImageData(0,0,1,1).data[3],
    text:document.body.innerText.slice(0,260),error:document.querySelector('.error')?.innerText}
    })()"#,
    )?;
    let hwnd = w.hwnd()?.0 as HWND;
    let flags = unsafe { GetWindowLongW(hwnd, GWL_EXSTYLE) } as u32;
    Ok(
        json!({"dom":dom,"shown":w.is_visible()?,"top":flags&WS_EX_TOPMOST!=0,
      "noActivate":flags&WS_EX_NOACTIVATE!=0,"foreground":unsafe{GetForegroundWindow()==hwnd},
      "decorated":w.is_decorated()?,"dpiScale":w.scale_factor()?,"monitors":w.available_monitors()?.len(),
      "size":w.inner_size()?,"position":w.outer_position()?}),
    )
}
fn click(w: &WebviewWindow, selector: &str) -> Result<()> {
    ensure!(eval(w,&format!("(()=>{{const el=document.querySelector({selector:?}); if(!el||el.disabled)return false;el.click();return true}})()"))?==true,"找不到可点击的 {selector}");
    sleep(Duration::from_millis(550));
    Ok(())
}
fn record(app: &AppHandle, stage: &str, entry: Value) -> Result<()> {
    use std::io::Write;
    let path = directory(app)?.join("events.jsonl");
    writeln!(
        std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)?,
        "{}",
        json!({"stage":stage,"utc":Clock::now().utc,"data":entry})
    )?;
    Ok(())
}
fn measure(app: &AppHandle, w: &WebviewWindow, name: &str) -> Result<()> {
    sleep(Duration::from_millis(750));
    let first = status(w)?;
    let a = sample()?;
    let start = Instant::now();
    sleep(Duration::from_secs(if name == "trayWarm" { 2 } else { 8 }));
    let b = sample()?;
    let dt = start.elapsed().as_secs_f64();
    let last = status(w)?;
    let frames = last["dom"]["frames"].as_i64().unwrap() - first["dom"]["frames"].as_i64().unwrap();
    let cores = std::thread::available_parallelism()?.get();
    let cost = (b.cpu - a.cpu) * 100. / dt;
    record(
        app,
        name,
        json!({"seconds":dt,"logical":cores,"cpuOne":cost,"cpuTotal":cost/cores as f64,"handles":[a.handles,b.handles],"draws":frames,
        "wsMiB":[a.mib,b.mib],"privateMiB":[a.private,b.private],"stablePIDs":a.pids==b.pids,"processes":a.pids.len(),"drawFPS":frames as f64/dt,"start":first,"end":last}),
    )?;
    ensure!(a.pids == b.pids, "进程树发生变化，请重新采样");
    ensure!(
        if matches!(name, "main" | "mini") {
            frames > 0
        } else {
            frames == 0
        },
        "绘制没有按可见性变化"
    );
    Ok(())
}
#[path = "memory_probe.rs"]
mod memory_probe;
#[path = "study_probe.rs"]
mod study_probe;
pub(super) use study_probe::{copy_study_fixture, copy_subject_fixture};
fn run_test(app: &AppHandle) -> Result<()> {
    let main = window(app, "main")?;
    for _ in 0..40 {
        sleep(Duration::from_millis(250));
        if eval(&main, "!!document.querySelector('.shell')")? == true {
            break;
        }
    }
    sleep(Duration::from_millis(850));
    let initial = status(&main)?;
    record(app, "initial", initial.clone())?;
    ensure!(initial["dom"]["model"] == "playing", "动画未就绪");
    if std::env::args().nth(1).as_deref() == Some("--retired-scene") {
        return retired_scene(app, &main);
    }
    if std::env::args().nth(1).as_deref() == Some("--subjects-reopen") {
        return study_probe::reopen_subjects(app, &main);
    }
    if std::env::args().nth(1).as_deref() == Some("--subjects") {
        return study_probe::subjects(app, &main);
    }
    if std::env::args().nth(1).as_deref() == Some("--study-reopen") {
        return study_probe::reopen(app, &main);
    }
    if std::env::args().any(|a| a == "--study") {
        return study_probe::run(app, &main);
    }
    if std::env::args().any(|a| a == "--scenes") {
        return scene_test(app, main);
    }
    if std::env::args().any(|a| a == "--memory") {
        return memory_probe::run(app, &main);
    }
    if std::env::args().any(|a| a == "--trend") {
        drop(main);
        return trend(app);
    }
    if std::env::args().any(|a| a == "--cycles") {
        drop(main);
        return cycles(app);
    }
    click(&main, "[data-toggle]")?;
    measure(app, &main, "main")?;
    let before = status(&main)?;
    eval(
        &main,
        "window.retired=document.querySelector('canvas');true",
    )?;
    click(&main, "[data-mini]")?;
    let mini = window(app, "mini")?;
    let after = status(&mini)?;
    record(
        app,
        "switch",
        json!({"before":before,"after":after,"hidden":status(&main)?}),
    )?;
    ensure!(
        after["shown"] == true
            && after["foreground"] == false
            && after["noActivate"] == true
            && after["top"] == true
            && after["dom"]["model"] == "playing"
            && !main.is_visible()?,
        "桌面模式错误"
    );
    ensure!(
        before["dom"]["state"]["id"] == after["dom"]["state"]["id"]
            && before["dom"]["state"]["id"].is_string(),
        "会话不一致"
    );
    ensure!(
        after["dom"]["alpha"] == 0
            && after["dom"]["body"] == "rgba(0, 0, 0, 0)"
            && after["decorated"] == false,
        "透明像素或边框异常"
    );
    ensure!(status(&main)?["dom"]["frames"] == 0, "隐藏主窗仍在播放");
    let first = eval(&main, "Number(window.retired.dataset.frames)")?;
    sleep(Duration::from_millis(950));
    let last = eval(&main, "Number(window.retired.dataset.frames)")?;
    ensure!(first == last, "已卸载的画布仍在绘制");
    record(
        app,
        "retiredCanvas",
        json!({"start":first,"end":last,"waitMs":950}),
    )?;
    eval(&main, "delete window.retired")?;
    drop(main);
    sleep(Duration::from_secs(9));
    ensure!(app.get_webview_window("main").is_none(), "主窗未释放");
    measure(app, &mini, "mini")?;
    click(&mini, "[data-toggle]")?;
    let paused = status(&mini)?;
    let from = mini.outer_position()?;
    move_mini(mini.clone(), -40, -40).map_err(anyhow::Error::msg)?;
    let moved = mini.outer_position()?;
    ensure!(from != moved, "未能移动小窗");
    click(&mini, "[data-menu]")?;
    click(&mini, "[data-pin]")?;
    click(&mini, "[data-lock]")?;
    move_mini(mini.clone(), 25, 25).map_err(anyhow::Error::msg)?;
    ensure!(mini.outer_position()? == moved, "锁定位置后仍能移动");
    let second = status(&mini)?;
    record(
        app,
        "paused",
        json!({"before":paused,"after":second,"lockedPosition":moved}),
    )?;
    ensure!(
        paused["dom"]["state"]["elapsed"] == second["dom"]["state"]["elapsed"]
            && second["top"] == false
            && second["shown"] == true
            && second["foreground"] == false
            && lock(app)?.desk.settings.locked,
        "暂停或置顶状态错误"
    );
    click(&mini, "[data-toggle]")?;
    eval(&mini,"document.querySelector('.mini-stage').dispatchEvent(new MouseEvent('dblclick',{bubbles:true}))")?;
    sleep(Duration::from_millis(1500));
    let main = window(app, "main")?;
    let back = status(&main)?;
    record(app, "back", back.clone())?;
    ensure!(
        main.is_visible()?
            && !mini.is_visible()?
            && back["dom"]["state"]["id"] == before["dom"]["state"]["id"],
        "未正确恢复"
    );
    click(&main, "[data-animation]")?;
    drop(mini);
    sleep(Duration::from_secs(9));
    measure(app, &main, "pausedScene")?;
    ensure!(status(&main)?["dom"]["model"] == "still", "动画未停止");
    click(&main, "[data-end]")?;
    click(&main, "[data-page='2']")?;
    click(&main, "[data-start]")?;
    click(&main, "[data-reveal]")?;
    click(&main, "[data-grade='3']")?;
    let view = snapshot(app)?;
    record(app, "persisted", view.clone())?;
    ensure!(
        view["summary"]["sessions"] == 1 && view["card"]["revision"] == 1,
        "复习或会话未保存"
    );
    click(&main, "[data-page='3']")?;
    ensure!(eval(&main, "!document.querySelector('[data-scene=quiet]')")? == true);
    click(&main, "[data-scene='lamplight']")?;
    let still = status(&main)?;
    record(app, "replaced", still.clone())?;
    ensure!(
        still["dom"]["model"] == "still" && lock(app)?.desk.settings.scene == "lamplight",
        "保留的静态画面未正确显示"
    );
    click(&main, "[data-animation]")?;
    // Force failure of the animation decoder only inside the test webview.
    eval(
        &main,
        "Object.defineProperty(window,'ImageDecoder',{value:undefined,configurable:true}); true",
    )?;
    click(&main, "[data-animation]")?;
    click(&main, "[data-animation]")?;
    let fallback = status(&main)?;
    record(app, "fallback", fallback.clone())?;
    ensure!(fallback["dom"]["model"] == "fallback", "降级未生效");
    click(&main, "[data-mini]")?;
    let mini = window(app, "mini")?;
    ensure!(
        mini.is_visible()? && mini.outer_position()? == moved,
        "小窗位置未保存"
    );
    click(&mini, "[data-menu]")?;
    click(&mini, "[data-pin]")?;
    let pinned = status(&mini)?;
    record(app, "repinned", pinned.clone())?;
    ensure!(
        pinned["top"] == true && pinned["shown"] == true && pinned["foreground"] == false,
        "重新置顶异常"
    );
    click(&mini, "[data-tray]")?;
    ensure!(
        !mini.is_visible()? && !main.is_visible()? && app.tray_by_id("study").is_some(),
        "托盘状态异常"
    );
    record(app, "hidden", status(&main)?)?;
    measure(app, &mini, "trayWarm")?;
    drop(main);
    drop(mini);
    sleep(Duration::from_secs(9));
    cold_tray(app)?;
    timed_switch(app, "main")?;
    let main = window(app, "main")?;
    click(&main, "[data-page='4']")?;
    click(&main, "[data-backup]")?;
    ensure!(
        eval(&main, "!!document.querySelector('[data-saved]')")? == true,
        "备份失败"
    );
    let backup = std::fs::read_dir(directory(app)?)?
        .flatten()
        .find(|e| {
            e.file_name().to_string_lossy().starts_with("backup-")
                && e.path().extension().is_some_and(|x| x == "db")
        })
        .ok_or_else(|| anyhow!("缺少备份文件"))?;
    let check = Service::boot(persistence::open(&backup.path())?, Clock::now())?;
    ensure!(
        check.view(Clock::now())?.card.revision == 1
            && check.view(Clock::now())?.summary.today
                == view["summary"]["today"].as_i64().unwrap(),
        "备份中的评分或时长不符"
    );
    record(
        app,
        "backup",
        json!({"review":1,"ms":view["summary"]["today"]}),
    )?;
    Ok(())
}
#[path = "lifecycle_probe.rs"]
mod lifecycle_probe;
use lifecycle_probe::*;
pub fn start(app: AppHandle) {
    std::thread::spawn(move || {
        if std::env::args().any(|a| a == "--inspect") {
            return;
        }
        let res = run_test(&app);
        let _ = record(
            &app,
            "result",
            json!({"ok":res.is_ok(),"error":res.err().map(|e|e.to_string())}),
        );
        app.exit(0);
    });
}

fn retired_scene(app: &AppHandle, w: &WebviewWindow) -> Result<()> {
    use memory_probe::{shot, wait};
    ensure!(
        lock(app)?.desk.settings.scene == "lamplight",
        "旧设置未回退"
    );
    ensure!(status(w)?["dom"]["scene"] == "松灯书屋");
    click(w, "[data-page='3']")?;
    wait(w,"document.querySelectorAll('.gallery article').length===1 && !!document.querySelector('[data-scene=lamplight]') && !document.querySelector('[data-scene=quiet]') && !!document.querySelector('[data-preview-stage] .model[data-mode=playing]')")?;
    shot(w, "scene-library")?;
    record(app, "retired_catalog", status(w)?)?;
    click(w, "[data-scene=lamplight]")?;
    click(w, "[data-animation]")?;
    wait(
        w,
        "!!document.querySelector('.stage .model[data-mode=still]')",
    )?;
    record(app, "paused_fallback", status(w)?)?;
    click(w, "[data-animation]")?;
    wait(
        w,
        "!!document.querySelector('.stage .model[data-mode=playing]')",
    )?;
    // Fail the decoder only in this isolated test WebView.
    eval(
        w,
        "Object.defineProperty(window,'ImageDecoder',{value:undefined,configurable:true}); true",
    )?;
    click(w, "[data-animation]")?;
    click(w, "[data-animation]")?;
    wait(
        w,
        "!!document.querySelector('.stage .model[data-mode=fallback]')",
    )?;
    record(app, "decoder_fallback", status(w)?)?;
    ensure!(lock(app)?.desk.settings.scene == "lamplight");
    Ok(())
}
