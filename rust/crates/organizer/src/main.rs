// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Organizer contributors - written with Claude (Anthropic)
//! Organizer: senza argomenti apre la finestra, con argomenti e' la riga di comando.
//! Su Windows l'eseguibile e' senza console: la riga di comando si aggancia a quella di chi l'ha
//! lanciato (vedi `avvio::console_windows`).
#![cfg_attr(all(windows, not(test)), windows_subsystem = "windows")]

fn main() -> std::process::ExitCode {
    organizer::avvio::principale()
}
