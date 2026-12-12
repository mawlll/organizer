// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Organizer contributors - written with Claude (Anthropic)
//! L'icona nell'area di notifica (Windows, Mac): con la finestra nascosta il programma resta
//! acceso, e le automazioni (Osserva) vanno avanti. Un clic sull'icona (o «Apri») riporta la
//! finestra, «Esci» chiude davvero. Su Linux le barre di sistema non sono tutte uguali: li' la
//! finestra si minimizza e basta (`disponibile()` e' falso).

use std::sync::mpsc::{self, Receiver};

use organizer_core::lingua::t;

/// Quello che l'utente chiede dall'icona.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Comando {
    Apri,
    Esci,
}

/// L'area di notifica c'e' su questo sistema?
pub const fn disponibile() -> bool {
    cfg!(any(windows, target_os = "macos"))
}

pub struct Vassoio {
    ricevi: Receiver<Comando>,
    #[cfg(any(windows, target_os = "macos"))]
    _icona: tray_icon::TrayIcon,
}

impl Vassoio {
    /// Mette l'icona. `None` = non si e' potuta mettere (il chiamante tiene la finestra visibile).
    #[cfg(any(windows, target_os = "macos"))]
    pub fn nuovo(ctx: &egui::Context) -> Option<Vassoio> {
        use tray_icon::menu::{Menu, MenuEvent, MenuItem};
        use tray_icon::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};

        let apri = MenuItem::new(t("Apri Master Organizer"), true, None);
        let esci = MenuItem::new(t("Esci"), true, None);
        let menu = Menu::new();
        menu.append_items(&[&apri, &esci]).ok()?;
        let (manda, ricevi) = mpsc::channel();
        let (id_apri, id_esci) = (apri.id().clone(), esci.id().clone());
        let (m1, c1) = (manda.clone(), ctx.clone());
        MenuEvent::set_event_handler(Some(std::sync::Arc::new(move |e: MenuEvent| {
            let comando = if e.id == id_apri {
                Comando::Apri
            } else if e.id == id_esci {
                Comando::Esci
            } else {
                return;
            };
            let _ = m1.send(comando);
            c1.request_repaint();
        })));
        let c2 = ctx.clone();
        TrayIconEvent::set_event_handler(Some(move |e: TrayIconEvent| {
            if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. }
            | TrayIconEvent::DoubleClick { button: MouseButton::Left, .. } = e
            {
                let _ = manda.send(Comando::Apri);
                c2.request_repaint();
            }
        }));
        let png = image::load_from_memory_with_format(include_bytes!("../risorse/icona.png"), image::ImageFormat::Png)
            .ok()?
            .to_rgba8();
        let icona = tray_icon::Icon::from_rgba(png.to_vec(), png.width(), png.height()).ok()?;
        let tray = TrayIconBuilder::new()
            .with_tooltip("Master Organizer")
            .with_icon(icona)
            .with_menu(Box::new(menu))
            .with_menu_on_left_click(false)
            .build()
            .ok()?;
        // a finestra nascosta il sistema non chiede piu' disegni da solo: un filo li chiede, cosi'
        // le automazioni (e i comandi dell'icona) girano. Il filo muore con il programma.
        let ctx = ctx.clone();
        let _ = std::thread::Builder::new().name("organizer: vassoio".into()).spawn(move || {
            loop {
                std::thread::sleep(std::time::Duration::from_millis(500));
                ctx.request_repaint();
            }
        });
        Some(Vassoio { ricevi, _icona: tray })
    }

    #[cfg(not(any(windows, target_os = "macos")))]
    pub fn nuovo(_ctx: &egui::Context) -> Option<Vassoio> {
        let _ = (mpsc::channel::<Comando>, t("Esci"));
        None
    }

    /// I comandi arrivati dall'icona dall'ultima volta.
    pub fn comandi(&self) -> Vec<Comando> {
        self.ricevi.try_iter().collect()
    }
}
