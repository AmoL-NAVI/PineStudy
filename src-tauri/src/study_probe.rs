use super::*;
use memory_probe::{shot, wait};

pub(super) fn run(app: &AppHandle, w: &WebviewWindow) -> Result<()> {
    let press = |selector: &str| click(w, selector);
    let save = |values: Value| -> Result<()> {
        wait(w, "!!document.querySelector('dialog[open]')")?;
        ensure!(
            eval(
                w,
                &format!(
                    r#"(()=>{{
 for(const [key,v] of Object.entries({values})){{
 const field=document.querySelector('dialog [name='+key+']');
 if(!field)return false;
 field.value=v;field.dispatchEvent(new Event('input',{{bubbles:true}}))
 }}return true}})()"#
                )
            )? == true
        );
        click(w, "dialog [type=submit]")?;
        wait(w, "!document.querySelector('dialog[open]')")
    };
    press("[data-page='5']")?;
    press("[data-new]")?;
    save(json!({"name":"线性代数精读","subject":"数学","target":12,"progress":6}))?;
    press(".increment")?;
    wait(
        w,
        "document.querySelector('.metrics strong')?.innerText==='58.33%'",
    )?;
    press("[data-new]")?;
    save(json!({"name":"中国古代文学史","subject":"文学","target":8,"progress":9}))?;
    press("[title=上移]:enabled")?;
    wait(
        w,
        "document.querySelector('.metrics strong')?.innerText==='112.5%'",
    )?;
    shot(w, "plans")?;
    record(app, "plans", status(w)?)?;
    press("[data-calendar]")?;
    press("[data-new]")?;
    save(
        json!({"subject":"数学","topic":"矩阵的秩","day":"2024-02-29","note":"用初等行变换求秩。"}),
    )?;
    press("[data-new]")?;
    save(json!({"subject":"文学","topic":"诗经六义"}))?;
    wait(
        w,
        "document.querySelectorAll('.journal article').length===2",
    )?;
    shot(w, "calendar")?;
    record(app, "leap", status(w)?)?;
    press("[title=编辑记录]")?;
    save(json!({"day":"2024-03-01","topic":"矩阵的秩与线性相关性"}))?;
    wait(
        w,
        "!!document.querySelector('[data-day=\"2024-03-01\"].marked.chosen')",
    )?;
    record(app, "march", status(w)?)?;
    press("[title=上个月]")?;
    press("[data-day='2024-02-29']")?;
    wait(w,"document.querySelectorAll('.journal article').length===1&&document.body.innerText.includes('诗经六义')")?;
    press(".today")?;
    press("[data-new]")?;
    save(json!({"subject":"阅读","topic":"乡土本色"}))?;
    press("[data-page='0']")?;
    wait(w,"document.querySelector('.summary')?.innerText.includes('1 条') && document.querySelector('.summary')?.innerText.includes('1 / 2')")?;
    shot(w, "home")?;
    record(app, "home", status(w)?)
}

pub(in crate::desktop) fn copy_study_fixture(dir: &std::path::Path) -> Result<()> {
    let pid = std::env::args()
        .nth(2)
        .ok_or_else(|| anyhow!("missing probe PID"))?
        .parse::<u32>()?;
    let source = dir.parent().unwrap().join(pid.to_string());
    ensure!(source.join("screens/calendar.png").is_file() && source.join("events.jsonl").is_file());
    // The previous process has exited. Include uncheckpointed WAL, regenerate SHM.
    for name in ["study.db", "study.db-wal"] {
        if name == "study.db" || source.join(name).exists() {
            std::fs::copy(source.join(name), dir.join(name))?;
        }
    }
    Ok(())
}

pub(super) fn reopen(app: &AppHandle, w: &WebviewWindow) -> Result<()> {
    click(w, "[data-page='5']")?;
    wait(w,"document.querySelectorAll('.plan').length===2 && document.querySelector('.metrics strong')?.innerText==='112.5%' && document.body.innerText.includes('58.33%')")?;
    record(app, "reopened", status(w)?)?;
    click(w, "[title=编辑计划与进度]")?;
    eval(w,"(()=>{let n=document.querySelector('[name=progress]');n.value='4';n.dispatchEvent(new Event('input',{bubbles:true}));return true})()")?;
    click(w, "dialog [type=submit]")?;
    wait(
        w,
        "document.querySelector('.metrics strong')?.innerText==='50%'",
    )?;
    click(w, "[title=删除计划]")?;
    click(w, "dialog [type=submit]")?;
    wait(w, "document.querySelectorAll('.plan').length===1")?;
    click(w, "[data-calendar]")?;
    wait(w, "document.body.innerText.includes('乡土本色')")?;
    click(w, "[title=删除记录]")?;
    click(w, "dialog [type=submit]")?;
    wait(w, "!document.querySelector('.journal article')")?;
    click(w, "[data-page='0']")?;
    wait(w,"document.querySelector('.summary')?.innerText.includes('0 条')&&document.querySelector('.summary')?.innerText.includes('0 / 1')")?;
    record(app, "after_delete", status(w)?)
}

pub(super) fn subjects(app: &AppHandle, w: &WebviewWindow) -> Result<()> {
    let choose = |key: &str| -> Result<()> {
        ensure!(eval(w,&format!("(()=>{{let el=document.querySelector('.subject select'),opt=el.querySelector('[data-command={key}]');el.selectedIndex=opt.index;el.dispatchEvent(new Event('change',{{bubbles:true}}));return true}})()"))? == true);
        wait(w, "!!document.querySelector('dialog.subject-editor[open]')")
    };
    let save = |name: &str| -> Result<()> {
        ensure!(eval(w,&format!("(()=>{{let el=document.querySelector('#subject-name');el.value={name:?};el.dispatchEvent(new Event('input',{{bubbles:true}}));return true}})()"))? == true);
        click(w, ".subject-editor button[type=submit]")
    };
    choose("add")?;
    save("英语")?;
    wait(
        w,
        "document.querySelector('.subject-editor [role=alert]')?.innerText.includes('已存在')",
    )?;
    save("数据结构")?;
    wait(w,"document.querySelector('.subject-name')?.innerText==='数据结构' && !document.querySelector('dialog.subject-editor[open]')")?;
    click(w, "[data-toggle]")?;
    wait(
        w,
        "document.querySelector('.subject select')?.disabled === true",
    )?;
    click(w, "[data-end]")?;
    choose("rename")?;
    save("408 数据结构")?;
    wait(
        w,
        "document.querySelector('.subject-name')?.innerText==='408 数据结构'",
    )?;
    shot(w, "home-subject")?;
    click(w, "[data-page='1']")?;
    wait(
        w,
        "document.querySelector('.line')?.innerText.includes('408 数据结构')",
    )?;
    record(app, "focus_subjects", status(w)?)?;
    let before = snapshot(app)?["summary"].clone();
    click(w, "[data-page='0']")?;
    choose("archive")?;
    shot(w, "confirm-archive")?;
    click(w, "[data-cancel-subject]")?;
    wait(w,"!document.querySelector('.subject-editor[open]') && document.querySelector('.subject-name')?.innerText==='408 数据结构'")?;
    choose("archive")?;
    click(w, ".subject-editor button[type=submit]")?;
    wait(w,"!document.querySelector('.subject-editor[open]') && document.querySelector('.subject-name')?.innerText==='英语' && ![...document.querySelectorAll('.subject option')].some(o=>o.value==='408 数据结构')")?;
    choose("add")?;
    save("408 数据结构")?;
    wait(
        w,
        "document.querySelector('.subject-editor [role=alert]')?.innerText.includes('已归档')",
    )?;
    click(w, "[data-cancel-subject]")?;
    choose("restore")?;
    wait(
        w,
        "document.querySelector('.archive-list li')?.innerText.includes('408 数据结构')",
    )?;
    shot(w, "recycle-bin")?;
    click(w, ".subject-editor footer button")?;
    click(w, "[data-page='1']")?;
    wait(
        w,
        "document.querySelector('.line')?.innerText.includes('408 数据结构')",
    )?;
    ensure!(snapshot(app)?["summary"] == before, "归档改变了历史统计");
    record(app, "focus_archived", status(w)?)
}

pub(in crate::desktop) fn copy_subject_fixture(dir: &std::path::Path) -> Result<()> {
    let pid = std::env::args()
        .nth(2)
        .ok_or_else(|| anyhow!("missing probe PID"))?
        .parse::<u32>()?;
    ensure!(pid != std::process::id());
    let source = dir.parent().unwrap().join(pid.to_string());
    let report = std::fs::read_to_string(source.join("events.jsonl"))?;
    ensure!(
        report
            .lines()
            .any(|l| l.contains("\"stage\":\"focus_archived\""))
            && report
                .lines()
                .last()
                .is_some_and(|l| l.contains("\"ok\":true") && l.contains("\"stage\":\"result\"")),
        "仅接受已完成的隔离科目探针"
    );
    for name in ["study.db", "study.db-wal"] {
        if name == "study.db" || source.join(name).exists() {
            std::fs::copy(source.join(name), dir.join(name))?;
        }
    }
    Ok(())
}

pub(super) fn reopen_subjects(app: &AppHandle, w: &WebviewWindow) -> Result<()> {
    let before = snapshot(app)?["summary"].clone();
    ensure!(before["subjects"]["408 数据结构"].as_i64().unwrap_or(0) > 0);
    wait(w,"document.querySelector('.subject-name')?.innerText==='英语' && ![...document.querySelectorAll('.subject option')].some(o=>o.value==='408 数据结构')")?;
    ensure!(eval(w,"(()=>{let el=document.querySelector('.subject select');el.selectedIndex=el.querySelector('[data-command=restore]').index;el.dispatchEvent(new Event('change',{bubbles:true}));return true})()")?==true);
    wait(
        w,
        "document.querySelector('.archive-list li')?.innerText.includes('408 数据结构')",
    )?;
    click(w, "[data-restore-subject]")?;
    wait(w,"!document.querySelector('.subject-editor[open]') && [...document.querySelectorAll('.subject option')].some(o=>o.value==='408 数据结构')")?;
    ensure!(eval(w,"(()=>{let el=document.querySelector('.subject select');el.value='408 数据结构';el.dispatchEvent(new Event('change',{bubbles:true}));return true})()")?==true);
    wait(
        w,
        "document.querySelector('.subject-name')?.innerText==='408 数据结构'",
    )?;
    ensure!(snapshot(app)?["summary"] == before, "恢复改变了历史统计");
    record(app, "focus_restored", status(w)?)
}
