//! `--control`: tray steps from stdin, one per line, for measurements and checks
//! that must not need a person clicking:
//!
//! - `close`: what the close button does with "Close to tray" on (remove the window,
//!   go headless); replies once headless.
//! - `open`: what the tray icon does; replies at the first frame of the new window,
//!   ending in `kept` when the views survived in the tray, else `new`.
//! - `keep` / `release`: set the tray memory policy for this run.
//! - `quit`.
//!
//! Each step is answered on stdout as `[shell] <step> <milliseconds>`; the first line
//! is `[shell] ready`.

use std::time::Instant;

use veelume_kit::gpui::{App, AppContext as _, AsyncApp};

use crate::settings::TrayMemory;

pub fn start(cx: &mut App) {
    cx.spawn(async move |cx: &mut AsyncApp| {
        println!("[shell] ready");
        loop {
            let line = cx
                .background_spawn(async {
                    let mut line = String::new();
                    std::io::stdin().read_line(&mut line).ok();
                    line
                })
                .await;
            let step = line.trim().to_string();
            let started = Instant::now();
            let mut outcome = "";
            match step.as_str() {
                "close" => {
                    let hidden = cx.update(crate::hide);
                    hidden.await;
                }
                "open" => {
                    let kept = cx.update(|cx| crate::shell(cx).frame.is_some());
                    outcome = if kept { " kept" } else { " new" };
                    let shown = cx.update(crate::show);
                    match shown.await {
                        Ok(handle) => {
                            let (done, frame) = futures::channel::oneshot::channel();
                            let _ = handle.update(cx, |_, window, _| {
                                window.refresh();
                                window.on_next_frame(move |_, _| {
                                    let _ = done.send(());
                                });
                            });
                            let _ = frame.await;
                        }
                        Err(error) => println!("[shell] error {error:#}"),
                    }
                }
                "keep" | "release" => {
                    let memory = if step == "keep" {
                        TrayMemory::KeepState
                    } else {
                        TrayMemory::ReleaseAll
                    };
                    cx.update(|cx| crate::shell_mut(cx).settings.desktop.tray_memory = memory);
                }
                _ => break,
            }
            println!(
                "[shell] {step} {:.1}{outcome}",
                started.elapsed().as_secs_f64() * 1000.
            );
        }
        cx.update(crate::quit);
    })
    .detach();
}
