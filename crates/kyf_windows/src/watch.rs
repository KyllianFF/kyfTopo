//! Suivre un programme et nommer chaque bibliothèque que Windows y charge, même rendue aussitôt. Pour les essais seulement.
//!
//! Il passe par ce que Windows donne aux débogueurs : la liste des bibliothèques présentes, lue après coup, n'aurait pas celles qui sont
//! reparties.

use std::io;
use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::process::Command;
use std::ptr::null_mut;
use std::time::{Duration, Instant};
use windows_sys::Win32::Foundation::{
    CloseHandle, DBG_CONTINUE, DBG_EXCEPTION_NOT_HANDLED, EXCEPTION_BREAKPOINT, HANDLE,
};
use windows_sys::Win32::Storage::FileSystem::{FILE_NAME_NORMALIZED, GetFinalPathNameByHandleW};
use windows_sys::Win32::System::Diagnostics::Debug::{
    CREATE_PROCESS_DEBUG_EVENT, CREATE_PROCESS_DEBUG_INFO, ContinueDebugEvent, DEBUG_EVENT,
    EXCEPTION_DEBUG_EVENT, EXIT_PROCESS_DEBUG_EVENT, LOAD_DLL_DEBUG_EVENT, WaitForDebugEventEx,
};
use windows_sys::Win32::System::Threading::{
    CREATE_NO_WINDOW, DEBUG_ONLY_THIS_PROCESS, DEBUG_PROCESS, TerminateProcess,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    FindWindowExW, GetWindowThreadProcessId, ICON_BIG, IsWindowVisible, SMTO_ABORTIFHUNG,
    SendMessageTimeoutW, WM_GETICON,
};

/// Ce qu'a fait le programme suivi.
#[derive(Debug, Default)]
pub struct Watched {
    /// Les bibliothèques chargées, dans l'ordre, là où elles sont vraiment. Un chemin vide : Windows ne l'a pas dit.
    pub libraries: Vec<PathBuf>,
    /// Le fichier de chaque programme suivi : le premier, puis ceux qu'il a lancés, si on les suit aussi.
    pub programs: Vec<PathBuf>,
    /// Son code de sortie, s'il s'est fini seul. Sinon, il a été arrêté après `quiet` sans nouvelle bibliothèque.
    pub code: Option<i32>,
    /// Il a montré une fenêtre qui a sa propre icône.
    pub icon: bool,
}

/// Lance ce programme et le suit, jusqu'à ce qu'il finisse ou ne charge plus rien pendant `quiet`. Il est alors arrêté.
///
/// # Errors
/// Le programme ne se lance pas, ou Windows ne le laisse pas suivre.
pub fn watch(command: &mut Command, quiet: Duration) -> io::Result<Watched> {
    follow(command, quiet, DEBUG_ONLY_THIS_PROCESS)
}

/// Le même, avec tout programme que celui-ci lance, et ceux que lancent ceux-là. Jusqu'à ce que tous finissent.
///
/// # Errors
/// Voir [`watch`].
pub fn watch_family(command: &mut Command, quiet: Duration) -> io::Result<Watched> {
    follow(command, quiet, DEBUG_PROCESS)
}

fn follow(command: &mut Command, quiet: Duration, whom: u32) -> io::Result<Watched> {
    let mut child = command.creation_flags(whom | CREATE_NO_WINDOW).spawn()?;
    let mut watched = Watched::default();
    // Ceux qui tournent : leur numéro, et leur poignée. Windows la reprend à leur fin.
    let mut alive: Vec<(u32, HANDLE)> = Vec::new();
    let mut last = Instant::now();
    let mut is_stopped = false;
    loop {
        if !is_stopped && last.elapsed() > quiet {
            watched.icon = alive.iter().any(|(process, _)| has_icon(*process));
            for (_, process) in &alive {
                // SAFETY: Windows a donné cette poignée, avec ce droit, et ne la reprend qu'après la fin que l'on n'a pas encore reçue.
                unsafe { TerminateProcess(*process, 1) };
            }
            is_stopped = true;
        }
        let mut event = DEBUG_EVENT::default();
        // SAFETY: `event` est à nous pendant l'appel. Le programme a été lancé par ce même fil, comme Windows le demande.
        if unsafe { WaitForDebugEventEx(&mut event, 100) } == 0 {
            continue;
        }
        let mut answer = DBG_CONTINUE;
        match event.dwDebugEventCode {
            LOAD_DLL_DEBUG_EVENT => {
                // SAFETY: pour cet événement, c'est cette partie de l'union qui est remplie.
                let file = unsafe { event.u.LoadDll.hFile };
                watched.libraries.push(path(file).unwrap_or_default());
                close(file);
                last = Instant::now();
            }
            CREATE_PROCESS_DEBUG_EVENT => {
                // SAFETY: pour cet événement, c'est cette partie de l'union qui est remplie. Les deux autres poignées sont à Windows.
                let CREATE_PROCESS_DEBUG_INFO { hFile, hProcess, .. } = unsafe { event.u.CreateProcessInfo };
                watched.programs.push(path(hFile).unwrap_or_default());
                close(hFile);
                alive.push((event.dwProcessId, hProcess));
                last = Instant::now();
            }
            EXIT_PROCESS_DEBUG_EVENT => alive.retain(|(process, _)| *process != event.dwProcessId),
            EXCEPTION_DEBUG_EVENT => {
                // SAFETY: pour cet événement, c'est cette partie de l'union qui est remplie.
                let code = unsafe { event.u.Exception.ExceptionRecord.ExceptionCode };
                // Windows s'arrête une fois au départ pour le débogueur. Le reste est au programme.
                if code != EXCEPTION_BREAKPOINT {
                    answer = DBG_EXCEPTION_NOT_HANDLED;
                }
            }
            _ => {}
        }
        // SAFETY: les numéros viennent de l'événement reçu, auquel on répond une seule fois.
        unsafe { ContinueDebugEvent(event.dwProcessId, event.dwThreadId, answer) };
        if event.dwDebugEventCode == EXIT_PROCESS_DEBUG_EVENT && alive.is_empty() {
            break;
        }
    }
    let status = child.wait()?;
    watched.code = status.code().filter(|_| !is_stopped);
    Ok(watched)
}

/// Le vrai chemin de ce fichier ouvert.
fn path(file: HANDLE) -> Option<PathBuf> {
    let mut text = vec![0_u16; 1024];
    let room = u32::try_from(text.len()).ok()?;
    // SAFETY: Windows écrit au plus `room` unités dans `text`, et refuse une poignée nulle.
    let length = unsafe { GetFinalPathNameByHandleW(file, text.as_mut_ptr(), room, FILE_NAME_NORMALIZED) };
    let length = usize::try_from(length).ok()?;
    if length == 0 || length >= text.len() {
        return None;
    }
    let text = String::from_utf16_lossy(&text[..length]);
    Some(text.strip_prefix(r"\\?\").unwrap_or(&text).into())
}

fn close(file: HANDLE) {
    if !file.is_null() {
        // SAFETY: Windows donne cette poignée au débogueur, qui la rend une fois.
        unsafe { CloseHandle(file) };
    }
}

/// Une fenêtre visible de ce programme a-t-elle sa propre icône ?
fn has_icon(process: u32) -> bool {
    let mut window = null_mut();
    loop {
        // SAFETY: les pointeurs nuls veulent dire « toute fenêtre du bureau » ; Windows refuse une fenêtre disparue.
        window = unsafe { FindWindowExW(null_mut(), window, std::ptr::null(), std::ptr::null()) };
        if window.is_null() {
            return false;
        }
        let mut owner = 0;
        // SAFETY: `owner` est à nous pendant l'appel.
        unsafe { GetWindowThreadProcessId(window, &mut owner) };
        // SAFETY: l'appel ne fait que lire.
        if owner != process || unsafe { IsWindowVisible(window) } == 0 {
            continue;
        }
        let mut icon = 0;
        // SAFETY: `icon` est à nous pendant l'appel ; une fenêtre qui ne répond pas est laissée au bout d'une seconde.
        let answered = unsafe {
            SendMessageTimeoutW(
                window,
                WM_GETICON,
                ICON_BIG as usize,
                0,
                SMTO_ABORTIFHUNG,
                1000,
                &mut icon,
            )
        };
        if answered != 0 && icon != 0 {
            return true;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Un programme de Windows, sans fenêtre, qui dure plus que l'essai.
    #[test]
    fn un_programme_qui_dure_est_arrete() {
        let mut command = Command::new("ping");
        command
            .args(["-n", "60", "127.0.0.1"])
            .stdout(std::process::Stdio::null());
        let started = Instant::now();
        let watched = watch(&mut command, Duration::from_secs(1)).unwrap();
        assert!(watched.code.is_none() && !watched.icon);
        assert!(started.elapsed() < Duration::from_secs(30));
        let first = watched.libraries.first().unwrap();
        assert!(first.ends_with("ntdll.dll"), "{first:?}");
    }

    /// Un programme de Windows qui en lance un autre : suivi seul, on n'en voit qu'un.
    #[test]
    fn la_famille_d_un_programme_se_suit_aussi() {
        let play = |watch: fn(&mut Command, Duration) -> io::Result<Watched>, count: &str, quiet| {
            let mut command = Command::new("cmd");
            command.args(["/d", "/c", "ping", "-n", count, "127.0.0.1"]);
            command.stdout(std::process::Stdio::null());
            let mut watched = watch(&mut command, Duration::from_secs(quiet)).unwrap();
            // Windows donne aussi une console à `cmd`.
            watched.programs.retain(|path| !path.ends_with("conhost.exe"));
            watched
        };
        let is_ping = |path: &PathBuf| path.to_string_lossy().to_lowercase().ends_with("ping.exe");
        let whole = play(watch_family, "1", 30);
        assert_eq!((whole.code, whole.programs.len()), (Some(0), 2), "{whole:?}");
        assert!(whole.programs.iter().any(is_ping));
        let first = play(watch, "1", 30);
        assert_eq!((first.code, first.programs.len()), (Some(0), 1), "{first:?}");
        // Arrêté, aucun des deux ne reste : sinon, l'attente durerait.
        let started = Instant::now();
        let stopped = play(watch_family, "60", 1);
        assert_eq!((stopped.code, stopped.programs.len()), (None, 2), "{stopped:?}");
        assert!(started.elapsed() < Duration::from_secs(30));
    }

    #[test]
    fn un_programme_qui_echoue_le_dit() {
        let mut command = Command::new("ping");
        command
            .arg("-option-inconnue")
            .stdout(std::process::Stdio::null());
        let watched = watch(&mut command, Duration::from_secs(30)).unwrap();
        assert_eq!(watched.code, Some(1));
    }
}
