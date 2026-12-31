//! Les onglets et leurs fichiers, avec un disque en mémoire qui tombe en panne et des fils simulés ; puis les vrais fils.
#![cfg(test)]

mod detour;
#[path = "../../../kyf_storage/tests/ecriture/faux_disque.rs"]
#[allow(
    dead_code,
    reason = "partagé avec les essais de kyf_storage, qui en emploient davantage"
)]
mod faux_disque;
mod fils;
mod hasard;
mod monde;
mod onglets;
mod reprise;
