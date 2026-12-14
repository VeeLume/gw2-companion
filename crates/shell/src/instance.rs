//! Single instance: a second launch hands over to the first (which shows its window)
//! and exits. Windows: a named mutex marks the first instance, a named event carries
//! the "show" request.

/// Either this process is the only instance, or another one was asked to show itself.
pub enum Instance {
    First(Guard),
    Handed,
}

/// Holds the instance mutex for the life of the process.
pub struct Guard {
    #[cfg(windows)]
    _mutex: windows::Win32::Foundation::HANDLE,
}

#[cfg(windows)]
fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}

/// Claim the instance for `id`. On [`Instance::First`], `on_show` runs (on a
/// background thread) whenever a later launch asks this one to show itself.
#[cfg(windows)]
pub fn claim(id: &str, on_show: impl Fn() + Send + 'static) -> Instance {
    use windows::Win32::Foundation::{ERROR_ALREADY_EXISTS, GetLastError, WAIT_OBJECT_0};
    use windows::Win32::System::Threading::{
        CreateEventW, CreateMutexW, INFINITE, SetEvent, WaitForSingleObject,
    };
    use windows::Win32::UI::WindowsAndMessaging::{ASFW_ANY, AllowSetForegroundWindow};
    use windows::core::PCWSTR;

    let mutex_name = wide(&format!("Local\\{id}.instance"));
    let event_name = wide(&format!("Local\\{id}.show"));
    // SAFETY: plain Win32 object calls with valid, NUL-terminated names.
    unsafe {
        let mutex = match CreateMutexW(None, true, PCWSTR(mutex_name.as_ptr())) {
            Ok(mutex) => mutex,
            Err(error) => {
                tracing::warn!(%error, "no instance mutex; running without single-instance");
                return Instance::First(Guard {
                    _mutex: Default::default(),
                });
            }
        };
        if GetLastError() == ERROR_ALREADY_EXISTS {
            // Create, not open: if the first instance has not made the event yet, this
            // makes it signalled, and the first one picks the request up on creation.
            if let Ok(event) = CreateEventW(None, false, false, PCWSTR(event_name.as_ptr())) {
                // Let the first instance take the foreground: this launch has it.
                let _ = AllowSetForegroundWindow(ASFW_ANY);
                let _ = SetEvent(event);
            }
            return Instance::Handed;
        }
        match CreateEventW(None, false, false, PCWSTR(event_name.as_ptr())) {
            Ok(event) => {
                let event = event.0 as isize;
                std::thread::Builder::new()
                    .name("instance-show".into())
                    .spawn(move || {
                        let event = windows::Win32::Foundation::HANDLE(event as *mut _);
                        while WaitForSingleObject(event, INFINITE) == WAIT_OBJECT_0 {
                            on_show();
                        }
                    })
                    .ok();
            }
            Err(error) => {
                tracing::warn!(%error, "no show event; a second launch will not raise this one")
            }
        }
        Instance::First(Guard { _mutex: mutex })
    }
}

#[cfg(not(windows))]
pub fn claim(_id: &str, _on_show: impl Fn() + Send + 'static) -> Instance {
    Instance::First(Guard {})
}

#[cfg(all(test, windows))]
mod tests {
    use std::sync::mpsc;
    use std::time::Duration;

    use super::{Instance, claim};

    #[test]
    fn a_second_claim_hands_over_and_the_first_is_asked_to_show() {
        let id = format!("veelume-shell-test-{}", std::process::id());
        let (shown, show_requests) = mpsc::channel();
        let first = claim(&id, move || {
            let _ = shown.send(());
        });
        assert!(matches!(first, Instance::First(_)));
        assert!(matches!(claim(&id, || {}), Instance::Handed));
        assert!(show_requests.recv_timeout(Duration::from_secs(5)).is_ok());
    }
}
