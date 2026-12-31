//! L'heure du calendrier de l'utilisateur.

use std::ptr::null;
use std::time::Duration;
use windows_sys::Win32::Foundation::{FILETIME, SYSTEMTIME};
use windows_sys::Win32::System::Time::{FileTimeToSystemTime, SystemTimeToTzSpecificLocalTime};

/// Du 1er janvier 1601, d'où Windows compte, au 1er janvier 1970, en secondes.
const BEFORE: u64 = 11_644_473_600;

/// L'année, le mois, le jour, l'heure et les minutes d'un temps écoulé depuis le 1er janvier 1970, à l'heure de ce poste ; heure d'été
/// comprise, telle qu'elle valait ce jour-là. `None` si Windows ne sait pas le dire.
pub fn local_time(time: Duration) -> Option<[u16; 5]> {
    let ticks = time.as_secs().checked_add(BEFORE)?.checked_mul(10_000_000)?;
    let file = FILETIME {
        dwLowDateTime: ticks as u32,
        dwHighDateTime: (ticks >> 32) as u32,
    };
    let (mut utc, mut local) = (SYSTEMTIME::default(), SYSTEMTIME::default());
    // SAFETY: les deux adresses sont à nous pendant l'appel ; Windows lit la première et écrit la seconde.
    let read = unsafe { FileTimeToSystemTime(&raw const file, &raw mut utc) };
    if read == 0 {
        return None;
    }
    // SAFETY: pareil. Un premier paramètre nul demande le fuseau de ce poste.
    let read = unsafe { SystemTimeToTzSpecificLocalTime(null(), &raw const utc, &raw mut local) };
    (read != 0).then_some([local.wYear, local.wMonth, local.wDay, local.wHour, local.wMinute])
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Le fuseau est celui de la machine : à quatorze heures près, c'est la bonne date.
    #[test]
    fn l_heure_locale_est_celle_du_jour() {
        let [year, month, day, hour, minute] = local_time(Duration::from_secs(1_798_727_280)).unwrap();
        assert!((year, month) == (2026, 12) || (year, month, day) == (2027, 1, 1));
        assert!(hour < 24 && [13, 28, 43, 58].contains(&minute));
        assert_eq!(local_time(Duration::MAX), None);
    }
}
