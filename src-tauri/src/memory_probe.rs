use super::*;
pub(super) fn shot(w: &WebviewWindow, label: &str) -> Result<()> {
    use windows_sys::Win32::{Graphics::Gdi::*, Storage::Xps::PrintWindow};
    let dir = directory(w.app_handle())?.join("screens");
    std::fs::create_dir_all(&dir)?;
    sleep(Duration::from_millis(250));
    let size = w.inner_size()?;
    let (x, y) = (size.width as i32, size.height as i32);
    let mut bytes = vec![0u8; (x * y * 4) as usize];
    unsafe {
        let hwnd = w.hwnd()?.0 as HWND;
        let dc = GetDC(hwnd);
        let mem = CreateCompatibleDC(dc);
        let bmp = CreateCompatibleBitmap(dc, x, y);
        let prev = SelectObject(mem, bmp);
        let done = PrintWindow(hwnd, mem, 3);
        SelectObject(mem, prev);
        let mut info = BITMAPINFO::default();
        info.bmiHeader = BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: x,
            biHeight: -y,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB,
            ..Default::default()
        };
        let rows = GetDIBits(
            mem,
            bmp,
            0,
            y as u32,
            bytes.as_mut_ptr().cast(),
            &mut info,
            DIB_RGB_COLORS,
        );
        DeleteObject(bmp);
        DeleteDC(mem);
        ReleaseDC(hwnd, dc);
        ensure!(done != 0 && rows == y, "截图失败");
    }
    for pixel in bytes.chunks_exact_mut(4) {
        pixel.swap(0, 2);
        pixel[3] = 255
    }
    let mut enc = png::Encoder::new(
        std::fs::File::create(dir.join(format!("{label}.png")))?,
        x as u32,
        y as u32,
    );
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    enc.write_header()?.write_image_data(&bytes)?;
    Ok(())
}
pub(super) fn wait(w: &WebviewWindow, js: &str) -> Result<()> {
    for _ in 0..300 {
        sleep(Duration::from_millis(55));
        if eval(w, js)? == true {
            return Ok(());
        }
        let err = eval(w, "document.querySelector('.warn,.error')?.textContent||''")?;
        ensure!(err == "", "界面错误 {err}");
    }
    anyhow::bail!(
        "等待超时 {js} {:?}",
        eval(w, "document.body.innerText.slice(0,200)")?
    )
}
fn press(w: &WebviewWindow, s: &str) -> Result<()> {
    let js=format!("(()=>{{let b=document.querySelector({s:?});if(!b||b.disabled)return false;b.click();return true}})()");
    wait(w, &js)
}
fn snap(app: &AppHandle) -> Result<Value> {
    let s = lock(app)?;
    let mut query=s.db.prepare("SELECT card_id,revision,due_ms,memory FROM scheduling_state WHERE revision>0 ORDER BY card_id")?;
    let rows = query
        .query_map([], |r| {
            Ok(json!([
                r.get::<_, i64>(0)?,
                r.get::<_, i64>(1)?,
                r.get::<_, i64>(2)?,
                r.get::<_, Option<String>>(3)?
            ]))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let counts=s.db.query_row("SELECT (SELECT count(*) FROM cards),(SELECT count(*) FROM review_log),(SELECT count(*) FROM assets),(SELECT count(*) FROM notes),(SELECT count(*) FROM sessions)",[],|r|Ok(json!([r.get::<_,i64>(0)?,r.get::<_,i64>(1)?,r.get::<_,i64>(2)?,r.get::<_,i64>(3)?,r.get::<_,i64>(4)?])))?;
    Ok(json!({"counts":counts,"state":rows}))
}

fn fill(w: &WebviewWindow, selector: &str, text: &str) -> Result<()> {
    wait(w,&format!("(()=>{{let el=document.querySelector({selector:?});if(!el)return false;el.value={text:?};el.dispatchEvent(new Event('input',{{bubbles:true}}));return true}})()"))
}
fn key(w: &WebviewWindow, key: &str, code: &str, ctrl: bool) -> Result<()> {
    sleep(Duration::from_millis(105));
    eval(w,&format!("window.dispatchEvent(new KeyboardEvent('keydown',{{key:{key:?},code:{code:?},ctrlKey:{ctrl}}}))"))?;
    Ok(())
}
fn home(w: &WebviewWindow) -> Result<()> {
    wait(w, "!!document.querySelector('[data-start]:enabled')")?;
    Ok(())
}
fn checks(app: &AppHandle) -> Result<Value> {
    let service = lock(app)?;
    let db = &service.db;
    let counts=db.query_row("SELECT (SELECT count(*) FROM review_log),(SELECT count(*) FROM effective_reviews),(SELECT count(*) FROM review_undo),(SELECT count(*) FROM assets),(SELECT count(*) FROM package_media),(SELECT count(*) FROM cards),(SELECT count(*) FROM notes)",[],|r|Ok(json!({"logs":r.get::<_,i64>(0)?,"effective":r.get::<_,i64>(1)?,"undo":r.get::<_,i64>(2)?,"assets":r.get::<_,i64>(3)?,"links":r.get::<_,i64>(4)?,"cards":r.get::<_,i64>(5)?,"notes":r.get::<_,i64>(6)?})))?;
    let mut sums = vec![];
    for sql in ["SELECT json_array(c.id,n.source,n.guid,c.template_ordinal,c.deck_id,c.face,c.edited,c.suspended,c.deleted,s.revision,s.memory,s.due_ms,s.retention,s.algorithm,n.fingerprint,n.tags) FROM cards c JOIN notes n ON n.id=c.note_id JOIN scheduling_state s ON s.card_id=c.id ORDER BY c.id",
 "SELECT json_array(id,card_id,rating,prior_revision,reviewed_ms,next_due_ms,raw,before_state,after_state,day,deck) FROM review_log ORDER BY id",
 "SELECT json_array(package,name,digest) FROM package_media ORDER BY package,name",
 "SELECT body FROM native_cards ORDER BY uid"]{
 let mut data=String::new();let mut st=db.prepare(sql)?;let mut rows=st.query([])?;
 while let Some(row)=rows.next()?{data.push_str(&row.get::<_,String>(0)?)}
 sums.push(crate::native::hash(data.as_bytes()));
 }
    ensure!(
        db.query_row("PRAGMA integrity_check", [], |r| r.get::<_, String>(0))? == "ok"
            && !db.prepare("PRAGMA foreign_key_check")?.exists([])?,
        "数据库完整性错误"
    );
    Ok(
        json!({"counts":counts,"identitySchedule":sums[0],"log":sums[1],"media":sums[2],"native":sums[3],"integrity":"ok"}),
    )
}
pub fn run(app: &AppHandle, w: &WebviewWindow) -> Result<()> {
    click(w, "[data-page='2']")?;
    home(w)?;
    ensure!(
        eval(w, "!document.querySelector('canvas')")? == true,
        "模型未卸载"
    );
    press(w, "[data-new-deck]")?;
    fill(w, "[data-deck-name]", "算法随记")?;
    press(w, "[data-save-deck]")?;
    home(w)?;
    press(w, "[data-manage]")?;
    fill(w, "[data-deck-name]", "算法与数据结构")?;
    press(w, "[data-save-deck]")?;
    wait(
        w,
        "document.querySelector('.chosen')?.innerText.includes('算法与数据结构')",
    )?;
    press(w, "[data-settings]")?;
    fill(w, "[data-limit]", "12")?;
    press(w, "[data-save-limit]")?;
    wait(w, "document.body.innerText.includes('0 / 12')")?;
    press(w, "[data-add]")?;
    fill(w, "[data-front]", "有序表的查找")?;
    fill(w, "[data-back]", "折半查找")?;
    fill(w, "[data-tags]", "查找 复习")?;
    shot(w, "01-add")?;
    press(w, "[data-save-card]")?;
    press(w, "[data-edit='2']")?;
    fill(w, "[data-front]", "折半查找的时间复杂度？")?;
    fill(w, "[data-back]", r"每轮缩小一半，最坏为 \(O(\log n)\)。")?;
    key(w, "Enter", "Enter", true)?;
    wait(
        w,
        "document.querySelector('[data-item]')?.innerText.includes('时间复杂度')",
    )?;
    fill(w, "[data-query]", "不存在")?;
    press(w, "[data-find]")?;
    wait(w, "document.body.innerText.includes('没有符合条件')")?;
    fill(w, "[data-query]", "折半")?;
    press(w, "[data-find]")?;
    wait(
        w,
        "document.querySelector('[data-item]')?.innerText.includes('时间复杂度')",
    )?;
    shot(w, "02-search")?;
    press(w, "[data-suspend]")?;
    wait(
        w,
        "document.querySelector('[data-suspend]')?.textContent==='恢复'",
    )?;
    press(w, "[data-suspend]")?;
    wait(
        w,
        "document.querySelector('[data-suspend]')?.textContent==='暂停'",
    )?;
    press(w, "[data-delete]")?;
    wait(w, "!document.querySelector('[data-item]')")?;
    wait(w,"(()=>{const s=document.querySelector('[data-filter]');s.value='deleted';s.dispatchEvent(new Event('change'));return true})()")?;
    press(w, "[data-delete]")?;
    wait(w, "!document.querySelector('[data-item]')")?;
    key(w, "Escape", "Escape", false)?;
    home(w)?;
    record(
        app,
        "deck-add-rename-limit-card-add-edit-search-suspend-resume-delete-restore",
        snap(app)?,
    )?;
    key(w, "r", "KeyR", false)?;
    wait(w, "!!document.querySelector('[data-card=\"2\"]')")?;
    key(w, " ", "Space", false)?;
    wait(w, "!!document.querySelector('[data-solution] .katex')")?;
    shot(w, "03-grade")?;
    key(w, "3", "Digit3", false)?;
    wait(
        w,
        "!!document.querySelector('[data-undo]')&&!document.querySelector('[data-card]')",
    )?;
    record(app, "keyboard-grade", snap(app)?)?;
    key(w, "z", "KeyZ", true)?;
    wait(
        w,
        "!!document.querySelector('[data-card=\"2\"]')&&!document.querySelector('[data-undo]')",
    )?;
    let undone = snap(app)?;
    ensure!(
        undone["state"][0][3].is_null() && undone["state"][0][2] == 0,
        "撤销后排程错误"
    );
    record(app, "keyboard-undo", undone)?;
    shot(w, "04-undo")?;
    press(w, "[data-reveal]")?;
    press(w, "[data-grade='4']")?;
    wait(
        w,
        "!!document.querySelector('[data-undo]')&&!document.querySelector('[data-card]')",
    )?;
    key(w, "Escape", "Escape", false)?;
    home(w)?;
    press(w, "[data-stats]")?;
    wait(
        w,
        "document.querySelector('.history tbody td:last-child')?.innerText==='1'",
    )?;
    shot(w, "05-stats")?;
    press(w, "[data-home]")?;
    home(w)?;
    press(w, "[data-export]")?;
    press(w, "[data-export-go]")?;
    wait(w, "!!document.querySelector('[data-exported]')")?;
    shot(w, "06-export")?;
    press(w, "[data-basic-export]")?;
    press(w, "[data-export-go]")?;
    wait(
        w,
        "document.querySelector('[data-exported]')?.innerText.includes('.apkg')",
    )?;
    let dir = directory(app)?;
    let file = std::fs::read_dir(&dir)?
        .flatten()
        .map(|x| x.path())
        .find(|x| x.extension().is_some_and(|e| e == "apkg"))
        .ok_or_else(|| anyhow!("未生成文件"))?;
    let package = crate::anki::inspect(&file)?;
    let report = package.preview(&lock(app)?.db)?;
    ensure!(
        report["cards"] == 1 && report["added"] == 0,
        "导出回读身份错误"
    );
    record(app, "export-reopen", report)?;
    press(w, "[data-home]")?;
    home(w)?;
    READ_NATIVE.store(true, std::sync::atomic::Ordering::SeqCst);
    press(w, "[data-import]")?;
    wait(
        w,
        "document.querySelector('.report')?.innerText.includes('PineStudy v1')",
    )?;
    shot(w, "06-native-import")?;
    let native_before = checks(app)?;
    press(w, "[data-confirm]")?;
    wait(w,"document.querySelector('.notice')?.textContent.includes('已导入 0 张') && !document.querySelector('.report')")?;
    ensure!(native_before == checks(app)?, "原生重导改变数据");
    record(app, "native-export-reimport", native_before)?;
    press(w, "[data-manage]")?;
    press(w, "[data-archive]")?;
    home(w)?;
    press(w, "[data-trash]")?;
    press(w, "[data-restore-deck]")?;
    wait(w, "!!document.querySelector('[data-deck=\"2\"]')")?;
    press(w, "[data-import]")?;
    wait(w,"document.querySelector('.report')?.innerText.includes('720') && document.querySelector('.report')?.innerText.includes('847')")?;
    shot(w, "07-preview")?;
    press(w, "[data-samples] summary")?;
    shot(w, "07-conversion")?;
    press(w, "[data-confirm]")?;
    wait(w, "!!document.querySelector('[data-deck=\"3\"]')")?;
    shot(w, "07-decks")?;
    for (kind, name, rating) in [("单选题", "choice", 3), ("综合应用题", "long", 2)] {
        let did =
            lock(app)?
                .db
                .query_row("SELECT min(id) FROM decks WHERE name=?", [kind], |r| {
                    r.get::<_, i64>(0)
                })?;
        press(w, &format!("[data-deck='{did}']"))?;
        wait(
            w,
            &format!("document.querySelector('.chosen')?.innerText.includes('{kind}')"),
        )?;
        press(w, "[data-start]")?;
        wait(w, "!!document.querySelector('[data-reveal]')")?;
        ensure!(eval(w,"!document.querySelector('[data-solution],.face script,.face iframe,.face [onclick]')&&!document.querySelector('.face').textContent.includes('SourceRecord')")?==true,"正面泄露");
        wait(
            w,
            &format!("document.querySelector('.face')?.innerText.includes('{kind}')"),
        )?;
        if name == "choice" {
            press(w, ".face .option")?;
            wait(w, "!!document.querySelector('.face .picked')")?
        }
        shot(w, &format!("408-{name}-front"))?;
        press(w, "[data-reveal]")?;
        wait(
            w,
            "document.querySelector('[data-solution] .face')?.textContent.length>0",
        )?;
        shot(w, &format!("408-{name}-back"))?;
        if name == "choice" {
            wait(w, "document.querySelectorAll('.face .correct').length===1")?
        }
        press(w, &format!("[data-grade='{rating}']"))?;
        wait(w,"!document.querySelector('[data-grade]')&&!!document.querySelector('[data-reveal]:enabled')")?;
        key(w, "Escape", "Escape", false)?;
        home(w)?;
        record(app, name, snap(app)?)?;
    }
    let saved = checks(app)?;
    record(app, "before-reimport", saved.clone())?;
    ensure!(
        saved["counts"]
            == json!({"logs":4,"effective":3,"undo":1,"assets":194,"links":194,"cards":849,"notes":849}),
        "验收计数异常"
    );
    press(w, "[data-import]")?;
    press(w, "[data-confirm]")?;
    wait(w,"document.querySelector('.notice')?.textContent.includes('已导入 0 张') && !document.querySelector('.report')")?;
    let check = checks(app)?;
    ensure!(check == saved, "重导覆盖数据");
    record(app, "after-reimport", check)?;
    let path = dir.join("study.db");
    {
        let mut service = lock(app)?;
        persistence::backup(&service.db, &dir.join("verified-backup.db"))?;
        let replacement = Service::boot(
            persistence::open(std::path::Path::new(":memory:"))?,
            Clock::now(),
        )?;
        drop(std::mem::replace(&mut *service, replacement));
        *service = Service::boot(persistence::open(&path)?, Clock::now())?;
    }
    let reopened = checks(app)?;
    ensure!(reopened == saved, "重开不一致");
    record(app, "reopen", reopened)?;
    press(w, "[data-deck='2']")?;
    wait(
        w,
        "document.querySelector('.chosen')?.innerText.includes('算法与数据结构')",
    )?;
    press(w, "[data-add]")?;
    select(w, "[data-kind]", "cloze")?;
    fill(
        w,
        "[data-front]",
        "二分查找每一步将搜索范围缩小为原来的{{c1::一半}}。",
    )?;
    fill(
        w,
        "[data-back]",
        r"最坏时间复杂度 \(O(\log n)\)。<pre><code>mid = (lo + hi) / 2</code></pre>",
    )?;
    shot(w, "08-cloze-editor")?;
    press(w, "[data-preview]")?;
    wait(w,"!!document.querySelector('.solution .katex') && !!document.querySelector('.solution mark') && !!document.querySelector('.solution code')")?;
    shot(w, "09-cloze-preview")?;
    press(w, "[data-save-card]")?;
    press(w, "[data-edit='850']")?;
    wait(w, "document.querySelector('[data-kind]')?.value==='cloze'")?;
    fill(w, "[data-tags]", "填空 测试")?;
    press(w, "[data-save-card]")?;
    press(w, "[data-new-card]")?;
    select(w, "[data-kind]", "choice")?;
    fill(
        w,
        "[data-front]",
        r#"<p>以下哪种结构遵循先进先出？</p><div class="choice"><b>A.</b> 栈</div><div class="choice"><b>B.</b> 队列</div>"#,
    )?;
    select(w, "[data-key]", "B")?;
    fill(w, "[data-back]", "队列从一端入队，从另一端出队。")?;
    wait(
        w,
        r#"(()=>{const el=document.querySelector('input[type=file]');if(!el)return false;
      const c=document.createElement('canvas');c.width=280;c.height=40;const ctx=c.getContext('2d');ctx.fillStyle='#e6eee5';ctx.fillRect(0,0,280,40);ctx.fillStyle='#426c56';ctx.font='16px sans-serif';ctx.fillText('入队 →   4    3    2    1   → 出队',25,26);
      const dt=new DataTransfer();dt.items.add(new File([Uint8Array.from(atob(c.toDataURL().split(',')[1]),x=>x.charCodeAt(0))],'test.png',{type:'image/png'}));el.files=dt.files;el.dispatchEvent(new Event('change'));return true})()"#,
    )?;
    wait(
        w,
        "document.querySelector('[data-front]')?.value.includes('pine-')",
    )?;
    press(w, "[data-preview]")?;
    wait(w, "document.querySelector('.face img')?.naturalWidth===280")?;
    shot(w, "10-image-preview")?;
    press(w, "[data-save-card]")?;
    wait(w, "!!document.querySelector('[data-item=\"851\"]')")?;
    key(w, "Escape", "Escape", false)?;
    home(w)?;
    press(w, "[data-start]")?;
    wait(w,"document.querySelector('[data-card=\"850\"] .face')?.textContent.includes('…') && !document.querySelector('.face').innerText.includes('一半')")?;
    press(w, "[data-reveal]")?;
    wait(
        w,
        "document.querySelector('.solution mark')?.textContent==='一半'",
    )?;
    shot(w, "11-cloze-reveal")?;
    press(w, "[data-grade='3']")?;
    wait(w,"document.querySelector('[data-card=\"851\"] img')?.naturalWidth===280 && !document.querySelector('.correct,.solution')")?;
    press(w, ".face .option")?;
    press(w, "[data-reveal]")?;
    wait(w,"document.querySelector('.option.correct')?.textContent.includes('队列') && !!document.querySelector('.picked:not(.correct)')")?;
    shot(w, "12-choice-reveal")?;
    press(w, "[data-grade='2']")?;
    wait(
        w,
        "!document.querySelector('[data-card]')&&!!document.querySelector('[data-undo]')",
    )?;
    let after = checks(app)?;
    ensure!(
        after["counts"]["cards"] == 851
            && after["counts"]["logs"] == 6
            && after["counts"]["assets"] == 195,
        "新增图文卡复习异常"
    );
    record(app, "cloze-edit-image-choice-review", after.clone())?;
    {
        let mut service = lock(app)?;
        let busy: i64 = service
            .db
            .query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |r| r.get(0))?;
        ensure!(busy == 0, "实窗测试检查点被阻塞");
        let replacement = Service::boot(
            persistence::open(std::path::Path::new(":memory:"))?,
            Clock::now(),
        )?;
        drop(std::mem::replace(&mut *service, replacement));
        *service = Service::boot(persistence::open(&path)?, Clock::now())?;
    }
    ensure!(checks(app)? == after, "图文卡重开不一致");
    record(app, "native-final-reopen", after)?;
    Ok(())
}
fn select(w: &WebviewWindow, selector: &str, value: &str) -> Result<()> {
    wait(w,&format!("(()=>{{const el=document.querySelector({selector:?});if(!el)return false;el.value={value:?};el.dispatchEvent(new Event('change'));return true}})()"))
}
