//! Où Windows cherche les bibliothèques que le programme demande en cours de route.

use windows_sys::Win32::System::LibraryLoader::{LOAD_LIBRARY_SEARCH_SYSTEM32, SetDefaultDllDirectories};

/// Une bibliothèque demandée par son seul nom ne se cherche plus que dans System32 : ni à côté du programme, ni dans le dossier courant, ni
/// dans le PATH. À appeler avant tout le reste : le réglage vaut pour tout le programme et ne se défait pas. Faux si Windows refuse.
#[must_use]
pub fn only_system_libraries() -> bool {
    // SAFETY: l'appel ne prend qu'un nombre, et ne change que l'ordre de recherche.
    unsafe { SetDefaultDllDirectories(LOAD_LIBRARY_SEARCH_SYSTEM32) != 0 }
}
