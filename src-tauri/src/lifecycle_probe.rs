use super::*;
pub(super) fn cold_tray(app: &AppHandle) -> Result<()> {
    ensure!(
        app.webview_windows().is_empty() && app.tray_by_id("study").is_some(),
        "托盘没有释放窗口"
    );
    let a = sample()?;
    let start = Instant::now();
    sleep(Duration::from_secs(8));
    let b = sample()?;
    let dt = start.elapsed().as_secs_f64();
    let cores = std::thread::available_parallelism()?.get();
    let cost = (b.cpu - a.cpu) * 100. / dt;
    record(
        app,
        "tray",
        json!({"seconds":dt,"logical":cores,"cpuOne":cost,"cpuTotal":cost/cores as f64,
    "wsMiB":[a.mib,b.mib],"privateMiB":[a.private,b.private],"handles":[a.handles,b.handles],"stablePIDs":a.pids==b.pids,
    "processes":a.pids.len(),"webviews":app.webview_windows().len(),"draws":0,"drawFPS":0}),
    )?;
    ensure!(app.webview_windows().is_empty(), "意外重建");
    Ok(())
}
pub(super) fn timed_switch(app: &AppHandle, label: &str) -> Result<()> {
    let cold = app.get_webview_window(label).is_none();
    let start = Instant::now();
    switch(app, label)?;
    let native = start.elapsed().as_millis();
    let w = window(app, label)?;
    while eval(
        &w,
        "!!document.querySelector('.model[data-mode=playing] canvas[data-frames]')",
    )? != true
    {
        ensure!(start.elapsed().as_secs() < 8, "{label} 首帧超时");
        sleep(Duration::from_millis(10));
    }
    let ready = start.elapsed().as_millis();
    let v = status(&w)?;
    let s = snapshot(app)?;
    ensure!(
        v["shown"] == true
            && (label != "mini" || (v["foreground"] == false && v["noActivate"] == true)),
        "显隐或焦点错误"
    );
    if let Some(id) = s["desk"]["current"]["id"].as_i64() {
        ensure!(v["dom"]["state"]["id"] == id.to_string(), "恢复后会话变更");
        let elapsed = v["dom"]["state"]["elapsed"]
            .as_str()
            .unwrap()
            .parse::<i64>()?;
        ensure!(
            (s["desk"]["current"]["elapsed"].as_i64().unwrap() - elapsed).abs() < 1600,
            "计时未同步"
        );
    }
    record(
        app,
        "ready",
        json!({"label":label,"cold":cold,"nativeMs":native,"frameMs":ready,"state":v["dom"]["state"],"webviews":app.webview_windows().len()}),
    )
}
fn point(app: &AppHandle, label: &str, start: Instant, index: i32) -> Result<()> {
    let s = sample()?;
    let mut frames = None;
    if let Some(w) = app.get_webview_window("mini") {
        if w.is_visible()? {
            frames = eval(
                &w,
                "Number(document.querySelector('canvas')?.dataset.frames||0)",
            )?
            .as_i64();
        }
    }
    let db = lock(app)?;
    let current = db.desk.current.as_ref();
    record(
        app,
        label,
        json!({"index":index,"seconds":start.elapsed().as_secs_f64(),"pids":s.pids,
    "cpuSeconds":s.cpu,"privateMiB":s.private,"wsMiB":s.mib,"handles":s.handles,
    "webviews":app.webview_windows().len(),"frames":frames,"elapsed":current.map(|s|s.elapsed),"id":current.map(|s|s.id)}),
    )
}
fn ledger(app: &AppHandle, expected: i64, tolerance: i64) -> Result<()> {
    let s = lock(app)?;
    let (count,ms,days):(i64,i64,i64)=s.db.query_row("SELECT count(*),sum(elapsed_ms),(SELECT sum(elapsed_ms) FROM session_days) FROM sessions WHERE ended_ms IS NOT NULL",[],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?)))?;
    record(
        app,
        "ledger",
        json!({"count":count,"ms":ms,"days":days,"expected":expected,"tolerance":tolerance,"summary":s.view(Clock::now())?.summary}),
    )?;
    ensure!(
        count == 1 && days == ms && (ms - expected).abs() <= tolerance && s.desk.current.is_none(),
        "会话账目异常"
    );
    Ok(())
}
pub(super) fn cycles(app: &AppHandle) -> Result<()> {
    let start = Instant::now();
    let reference = Clock::now();
    focus_action(app.clone(), 0, Action::Start).map_err(anyhow::Error::msg)?;
    let geometry = window(app, "main")?.inner_size()?;
    for i in 1..=100 {
        timed_switch(app, "mini")?;
        switch(app, "tray")?;
        ensure!(
            app.webview_windows()
                .values()
                .all(|v| !v.is_visible().unwrap_or(true)),
            "托盘仍可见"
        );
        if matches!(i, 25 | 50 | 75 | 100) {
            sleep(Duration::from_secs(9));
            point(app, "released", start, i)?;
            ensure!(app.webview_windows().is_empty(), "延时回收失败");
        }
        timed_switch(app, "main")?;
        ensure!(
            window(app, "main")?.inner_size()? == geometry,
            "主窗尺寸漂移，第 {i} 轮"
        );
        if i % 5 == 1 || i % 5 == 4 {
            point(app, "round", start, i)?;
        }
    }
    record(app, "geometry", json!({"unchanged":geometry,"rounds":100}))?;
    focus_action(app.clone(), 1, Action::Finish).map_err(anyhow::Error::msg)?;
    let end = Clock::now();
    record(
        app,
        "reference",
        json!({"awake":end.awake-reference.awake,"ticks":end.ticks-reference.ticks,"wall":start.elapsed().as_millis()}),
    )?;
    ledger(app, end.awake - reference.awake, 300)?;
    // A hidden memory page can hold an editor or a pending import.
    let w = window(app, "main")?;
    click(&w, "[data-page='2']")?;
    switch(app, "tray")?;
    sleep(Duration::from_secs(8));
    ensure!(
        app.get_webview_window("main").is_some() && page(app) == 2,
        "未保留编辑页"
    );
    switch(app, "main")?;
    record(app, "protected", status(&w)?)
}
pub(super) fn trend(app: &AppHandle) -> Result<()> {
    focus_action(app.clone(), 0, Action::Start).map_err(anyhow::Error::msg)?;
    timed_switch(app, "mini")?;
    let start = Instant::now();
    for i in 0..=60 {
        let due = Duration::from_secs(i as u64 * 30);
        sleep(due.saturating_sub(start.elapsed()));
        point(app, "trend", start, i)?;
        if i == 40 {
            switch(app, "tray")?;
        }
    }
    ledger(app, 1500000, 0)?;
    ensure!(app.webview_windows().is_empty(), "托盘未释放");
    timed_switch(app, "mini")?;
    record(app, "restored", status(&window(app, "mini")?)?)
}

pub(super) fn scene_test(app: &AppHandle, main: WebviewWindow) -> Result<()> {
    use memory_probe::{shot, wait};
    shot(&main, "main")?;
    click(&main, "[data-toggle]")?;
    click(&main, "[data-page='3']")?;
    shot(&main, "catalog")?;
    for id in [
        "independent-fixture",
        "brinewatch",
        "snow-night-book-tram",
        "harumachi-halt",
    ] {
        click(&main, "[data-import-scene]")?;
        wait(&main,&format!("!!document.querySelector('[data-scene={id}]') && !!document.querySelector('[data-preview-stage] [data-mode=playing]')"))?;
        ensure!(
            lock(app)?.desk.settings.scene == "lamplight",
            "预览改变当前选择"
        );
        record(app, "preview", status(&main)?)?;
        if id != "independent-fixture" {
            shot(&main, id)?;
        }
    }
    click(&main, "[data-import-scene]")?;
    let message = eval(&main, "document.querySelector('.error')?.innerText")?;
    ensure!(
        message.as_str().is_some_and(|x| x.contains("已安装")),
        "没有拒绝重名 {message}"
    );
    record(app, "conflict", message)?;
    click(&main, ".error")?;
    click(&main, "[data-preview=brinewatch]")?;
    click(&main, "[data-use-scene]")?;
    wait(
        &main,
        "document.querySelector('.stage canvas')?.getAttribute('aria-label')==='海崖灯塔'",
    )?;
    record(app, "selected", status(&main)?)?;
    shot(&main, "selected")?;
    switch(app, "mini")?;
    let mini = window(app, "mini")?;
    wait(
        &mini,
        "!!document.querySelector('.model[data-mode=playing]')",
    )?;
    click(&mini, "[data-menu]")?;
    shot(&mini, "menu")?;
    for z in [125, 150, 100] {
        click(&mini, &format!("[data-zoom='{z}']"))?;
        let v = status(&mini)?;
        let width = v["dom"]["bounds"]["width"].as_f64().unwrap() * v["dpiScale"].as_f64().unwrap();
        let expected = match z {
            125 => 480.,
            150 => 720.,
            _ => 240.,
        };
        ensure!(
            v["dom"]["scene"] == "海崖灯塔"
                && (width - expected).abs() < 0.5
                && v["foreground"] == false,
            "小窗选景或缩放异常 {v}"
        );
        record(app, "zoom", v)?;
    }
    click(&mini, "[data-menu]")?;
    shot(&mini, "mini")?;
    drop(main);
    drop(mini);
    switch(app, "tray")?;
    sleep(Duration::from_secs(9));
    ensure!(app.webview_windows().is_empty(), "未释放");
    timed_switch(app, "main")?;
    let main = window(app, "main")?;
    ensure!(
        status(&main)?["dom"]["scene"] == "海崖灯塔",
        "重建后选景丢失"
    );
    ensure!(
        persistence::load(&lock(app)?.db)?.settings.scene == "brinewatch",
        "选景未入库"
    );
    record(app, "sceneRestore", status(&main)?)?;
    click(&main, "[data-end]")?;
    // Damage only an installed copy under this probe's isolated profile.
    let path = directory(app)?.join("scenes-v1/scene-brinewatch.pinescene");
    std::fs::write(path, b"truncated")?;
    click(&main, "[data-animation]")?;
    wait(
        &main,
        "document.querySelector('.stage canvas')?.getAttribute('aria-label')==='松灯书屋'",
    )?;
    record(app, "corruptFallback", status(&main)?)?;
    ensure!(
        snapshot(app)?["summary"]["sessions"] == 1,
        "切换场景重复入账"
    );
    Ok(())
}
