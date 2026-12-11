// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Organizer contributors - written with Claude (Anthropic)
//! Su Windows mette nell'exe l'icona e le informazioni di versione (Proprietà > Dettagli),
//! con `rc.exe` del Windows SDK. Senza SDK l'exe si fa lo stesso, solo senza icona: un avviso.

fn main() {
    println!("cargo:rerun-if-changed=risorse/icona.ico");
    println!("cargo:rerun-if-changed=build.rs");
    #[cfg(windows)]
    risorsa_windows();
}

#[cfg(windows)]
// lo script di build gira fuori dal programma: le variabili di Cargo si leggono cosi'
#[allow(clippy::disallowed_methods)]
fn risorsa_windows() {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let mut r = winresource::WindowsResource::new();
    r.set_icon("risorse/icona.ico")
        .set("ProductName", "Master Organizer")
        .set("FileDescription", "Master Organizer")
        .set("CompanyName", "Master Organizer contributors")
        .set("LegalCopyright", "GPL-3.0-or-later")
        .set("OriginalFilename", "Organizer.exe")
        .set("InternalName", "Organizer");
    if let Err(e) = r.compile() {
        println!("cargo:warning=icona e versione non messe nell'exe: {e}");
    }
}
