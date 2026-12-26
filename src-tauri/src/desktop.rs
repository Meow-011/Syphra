//! Desktop integration: progress on the taskbar button, a notification when the
//! queue finishes, and a question before closing while downloads run.
//!
//! All of it is driven from Rust, so the webview needs no extra permissions.

use std::{
    sync::atomic::{AtomicBool, Ordering},
    time::Duration,
};

use tauri::{
    AppHandle, Manager, Window, WindowEvent,
    window::{ProgressBarState, ProgressBarStatus},
};
use tauri_plugin_dialog::{DialogExt, MessageDialogButtons, MessageDialogKind};
use tauri_plugin_notification::NotificationExt;
use tokio::sync::mpsc::UnboundedReceiver;

use crate::state::{AppState, Finished};

/// How often the taskbar progress is brought up to date.
const TASKBAR_TICK: Duration = Duration::from_secs(1);
/// While finished downloads wait to be announced, how often to look whether the
/// queue is done (a batch is announced once, at the end).
const IDLE_CHECK: Duration = Duration::from_secs(2);

pub fn start(app: &AppHandle, finished: UnboundedReceiver<Finished>) {
    app.manage(CloseGuard::default());

    // A click on the notification brings Syphra to the front.
    let handle = app.clone();
    let _ = app.notification().on_action(move |action| {
        if action.action_id() == "tap" {
            show_main_window(&handle);
        }
    });

    tauri::async_runtime::spawn(taskbar_progress(app.clone()));
    tauri::async_runtime::spawn(finish_notifications(app.clone(), finished));
}

pub fn show_main_window(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.unminimize();
        let _ = window.show();
        let _ = window.set_focus();
    }
}

// ---- taskbar ----

#[derive(Debug, Clone, Copy, PartialEq)]
enum Taskbar {
    Idle,
    /// Downloads run but none reports a percentage yet.
    Busy,
    Percent(u64),
}

async fn taskbar_progress(app: AppHandle) {
    let mut shown = Taskbar::Idle;
    let mut tick = tokio::time::interval(TASKBAR_TICK);
    loop {
        tick.tick().await;
        let activity = app.state::<AppState>().manager.activity();
        let next = match (activity.running, activity.percent) {
            (0, _) => Taskbar::Idle,
            (_, Some(percent)) => Taskbar::Percent(percent.clamp(0.0, 100.0).round() as u64),
            (_, None) => Taskbar::Busy,
        };
        if next == shown {
            continue;
        }
        let Some(window) = app.get_webview_window("main") else {
            continue;
        };
        let (status, progress) = match next {
            Taskbar::Idle => (ProgressBarStatus::None, None),
            Taskbar::Busy => (ProgressBarStatus::Indeterminate, None),
            Taskbar::Percent(p) => (ProgressBarStatus::Normal, Some(p)),
        };
        let state = ProgressBarState {
            status: Some(status),
            progress,
        };
        match window.set_progress_bar(state) {
            Ok(()) => shown = next,
            Err(e) => tracing::debug!(error = %e, "taskbar progress unavailable"),
        }
    }
}

// ---- notifications ----

async fn finish_notifications(app: AppHandle, mut finished: UnboundedReceiver<Finished>) {
    let mut pending: Vec<Finished> = Vec::new();
    loop {
        tokio::select! {
            next = finished.recv() => match next {
                Some(job) => pending.push(job),
                None => return,
            },
            () = tokio::time::sleep(IDLE_CHECK), if !pending.is_empty() => {}
        }
        let state = app.state::<AppState>();
        if pending.is_empty() || !state.manager.is_idle() {
            continue;
        }
        let batch = std::mem::take(&mut pending);
        // Someone looking at the window sees the list already.
        if state.settings().notify_on_finish && !window_active(&app) {
            notify(&app, &batch);
        }
    }
}

fn window_active(app: &AppHandle) -> bool {
    app.get_webview_window("main")
        .is_some_and(|w| w.is_focused().unwrap_or(false) && !w.is_minimized().unwrap_or(false))
}

fn notify(app: &AppHandle, batch: &[Finished]) {
    let (title, body) = notification_text(batch);
    match app.notification().builder().title(title).body(body).show() {
        Ok(()) => tracing::info!(finished = batch.len(), "showed a finish notification"),
        Err(e) => tracing::warn!(error = %e, "could not show a notification"),
    }
}

fn notification_text(batch: &[Finished]) -> (String, String) {
    let ok = batch.iter().filter(|f| f.ok).count();
    let failed = batch.len() - ok;
    let others = || match batch {
        [] => String::new(),
        [first] => first.title.clone(),
        [first, rest @ ..] => format!("{} และอีก {} รายการ", first.title, rest.len()),
    };
    match (batch, ok, failed) {
        ([one], _, _) if one.ok => ("ดาวน์โหลดเสร็จแล้ว".to_owned(), one.title.clone()),
        ([one], _, _) => ("ดาวน์โหลดไม่สำเร็จ".to_owned(), one.title.clone()),
        (_, _, 0) => (format!("ดาวน์โหลดเสร็จ {ok} รายการ"), others()),
        (_, 0, _) => (format!("ดาวน์โหลดไม่สำเร็จ {failed} รายการ"), others()),
        _ => (
            "ดาวน์โหลดเสร็จแล้ว".to_owned(),
            format!("สำเร็จ {ok} รายการ · ไม่สำเร็จ {failed} รายการ"),
        ),
    }
}

// ---- closing while downloading ----

#[derive(Default)]
pub struct CloseGuard {
    /// The user chose to close anyway.
    confirmed: AtomicBool,
    /// The question is on screen already.
    asking: AtomicBool,
}

/// Closing the window while downloads run asks first. They would pause and
/// continue next time, but closing by accident shouldn't stop them.
pub fn on_window_event(window: &Window, event: &WindowEvent) {
    let WindowEvent::CloseRequested { api, .. } = event else {
        return;
    };
    let running = window.state::<AppState>().manager.running_count();
    let guard = window.state::<CloseGuard>();
    if running == 0 || guard.confirmed.load(Ordering::SeqCst) {
        return;
    }
    api.prevent_close();
    if guard.asking.swap(true, Ordering::SeqCst) {
        return;
    }
    let target = window.clone();
    window
        .dialog()
        .message(format!(
            "กำลังดาวน์โหลดอยู่ {running} รายการ ถ้าปิดตอนนี้ การดาวน์โหลดจะหยุดชั่วคราว \
             โดยเก็บส่วนที่โหลดแล้วไว้ เปิด Syphra อีกครั้งเพื่อดาวน์โหลดต่อได้"
        ))
        .title("ปิด Syphra ตอนนี้เลยไหม")
        .kind(MessageDialogKind::Warning)
        .buttons(MessageDialogButtons::OkCancelCustom(
            "ปิดแอป".to_owned(),
            "ยังไม่ปิด".to_owned(),
        ))
        .parent(window)
        .show(move |close| {
            let guard = target.state::<CloseGuard>();
            guard.asking.store(false, Ordering::SeqCst);
            if close {
                guard.confirmed.store(true, Ordering::SeqCst);
                if let Err(e) = target.close() {
                    tracing::warn!(error = %e, "could not close the window");
                }
            }
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn job(title: &str, ok: bool) -> Finished {
        Finished {
            title: title.to_owned(),
            ok,
        }
    }

    #[test]
    fn one_notification_per_batch() {
        let (title, body) = notification_text(&[job("A", true)]);
        assert_eq!((title.as_str(), body.as_str()), ("ดาวน์โหลดเสร็จแล้ว", "A"));
        let (title, _) = notification_text(&[job("A", false)]);
        assert_eq!(title, "ดาวน์โหลดไม่สำเร็จ");
        let (title, body) = notification_text(&[job("A", true), job("B", true), job("C", true)]);
        assert_eq!(title, "ดาวน์โหลดเสร็จ 3 รายการ");
        assert_eq!(body, "A และอีก 2 รายการ");
        let (_, body) = notification_text(&[job("A", true), job("B", false)]);
        assert_eq!(body, "สำเร็จ 1 รายการ · ไม่สำเร็จ 1 รายการ");
    }
}
