//! Les onglets et leurs fichiers, avec un disque en mémoire qui tombe en panne et des fils simulés ; puis les vrais fils.
#![cfg(test)]

mod ailleurs;
mod corbeille;
mod detour;
mod emplacements;
#[path = "../../../kyf_storage/tests/ecriture/faux_disque.rs"]
#[allow(
    dead_code,
    reason = "partagé avec les essais de kyf_storage, qui en emploient davantage"
)]
mod faux_disque;
mod fils;
mod gestes;
mod hasard;
mod lancement;
mod monde;
mod onglets;
mod passe;
mod protege;
mod recents;
mod reglages;
mod relecture;
mod reprise;
