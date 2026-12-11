//! Une seule instance par app, comme sur un téléphone : fermer la fenêtre met l'app en veille,
//! la rouvrir réveille l'instance déjà lancée, et le store peut la « fermer complètement ».
//!
//! Signaux Windows nommés (session de l'utilisateur) :
//!   Local\BoxStreamz-<id>-run   mutex tenu tant que l'app tourne
//!   Local\BoxStreamz-<id>-show  événement « réafficher la fenêtre »
//!   Local\BoxStreamz-<id>-quit  événement « fermer complètement »
use windows::{
    Win32::{
        Foundation::{CloseHandle, ERROR_ALREADY_EXISTS, GetLastError, HANDLE},
        System::Threading::{
            CreateEventW, CreateMutexW, EVENT_MODIFY_STATE, INFINITE, OpenEventW, OpenMutexW, SYNCHRONIZATION_SYNCHRONIZE,
            SetEvent, WaitForMultipleObjects,
        },
    },
    core::HSTRING,
};

fn name(id: &str, what: &str) -> HSTRING {
    HSTRING::from(format!(r"Local\BoxStreamz-{id}-{what}"))
}

/// L'app `id` est-elle lancée (visible ou en veille) ?
pub fn is_running(id: &str) -> bool {
    match unsafe { OpenMutexW(SYNCHRONIZATION_SYNCHRONIZE, false, &name(id, "run")) } {
        Ok(h) => {
            unsafe { CloseHandle(h).ok() };
            true
        }
        Err(_) => false,
    }
}

/// Envoie « show » ou « quit » à l'instance lancée. Renvoie false si aucune ne tourne.
pub fn signal(id: &str, what: &str) -> bool {
    match unsafe { OpenEventW(EVENT_MODIFY_STATE, false, &name(id, what)) } {
        Ok(h) => unsafe {
            let ok = SetEvent(h).is_ok();
            let _ = CloseHandle(h);
            ok
        },
        Err(_) => false,
    }
}

/// Garde l'instance unique tant qu'elle vit.
pub struct Instance {
    _mutex: HANDLE,
}

pub enum Signal {
    Show,
    Quit,
}

impl Instance {
    /// Prend la place de l'instance unique ; `None` si l'app tourne déjà.
    /// `on_signal` est appelé depuis un fil dédié à chaque « show » / « quit ».
    pub fn acquire(id: &str, on_signal: impl Fn(Signal) + Send + 'static) -> Option<Instance> {
        unsafe {
            let m = CreateMutexW(None, true, &name(id, "run")).ok()?;
            if GetLastError() == ERROR_ALREADY_EXISTS {
                let _ = CloseHandle(m);
                return None;
            }
            let show = CreateEventW(None, false, false, &name(id, "show")).ok()?;
            let quit = CreateEventW(None, false, false, &name(id, "quit")).ok()?;
            // Les HANDLE ne sont pas Send : on passe leurs valeurs au fil d'écoute.
            let (s, q) = (show.0 as usize, quit.0 as usize);
            std::thread::spawn(move || {
                let hs = [HANDLE(s as _), HANDLE(q as _)];
                loop {
                    let r = WaitForMultipleObjects(&hs, false, INFINITE).0;
                    match r {
                        0 => on_signal(Signal::Show),
                        1 => on_signal(Signal::Quit),
                        _ => break,
                    }
                }
            });
            Some(Instance { _mutex: m })
        }
    }
}
