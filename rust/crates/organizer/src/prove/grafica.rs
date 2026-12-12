// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Organizer contributors - written with Claude (Anthropic)
//! Collaudi della scelta della grafica (senza aprire finestre).

use super::*;

#[test]
fn ordine_delle_grafiche() {
    assert_eq!(ordine(None), [Motore::Wgpu, Motore::Glow]);
    assert_eq!(ordine(Some("wgpu")), [Motore::Wgpu]);
    assert_eq!(ordine(Some(" GLOW ")), [Motore::Glow]);
    assert_eq!(ordine(Some("opengl")), [Motore::Glow]);
    assert_eq!(ordine(Some("boh")), [Motore::Wgpu, Motore::Glow]);
}

#[test]
fn adattatori_veri_prima_del_software() {
    use wgpu::{Backend, DeviceType};
    let mut tutti = vec![
        (DeviceType::Cpu, Backend::Dx12),
        (DeviceType::DiscreteGpu, Backend::Gl),
        (DeviceType::VirtualGpu, Backend::Vulkan),
        (DeviceType::DiscreteGpu, Backend::Dx12),
        (DeviceType::IntegratedGpu, Backend::Vulkan),
    ];
    tutti.sort_by_key(|(t, b)| rango(*t, *b));
    assert_eq!(
        tutti,
        [
            (DeviceType::IntegratedGpu, Backend::Vulkan),
            (DeviceType::DiscreteGpu, Backend::Dx12),
            (DeviceType::DiscreteGpu, Backend::Gl),
            (DeviceType::VirtualGpu, Backend::Vulkan),
            (DeviceType::Cpu, Backend::Dx12), // WARP: ultimo, ma ammesso
        ]
    );
}

#[test]
fn opzioni_della_finestra() {
    for m in [Motore::Wgpu, Motore::Glow] {
        let o = opzioni(m, false);
        assert_eq!(o.renderer, if m == Motore::Wgpu { eframe::Renderer::Wgpu } else { eframe::Renderer::Glow });
        assert_eq!(o.viewport.title.as_deref(), Some(app::titolo_finestra().as_str()));
        assert_eq!(o.viewport.min_inner_size, Some(egui::vec2(900.0, 560.0)));
        assert_eq!(o.viewport.inner_size, Some(egui::vec2(1200.0, 760.0)));
        assert!(o.viewport.icon.is_some(), "icona della finestra");
        assert!(!o.persist_window);
        match &o.wgpu_options.wgpu_setup {
            WgpuSetup::CreateNew(s) => assert!(s.native_adapter_selector.is_some()),
            WgpuSetup::Existing(_) => panic!("atteso CreateNew"),
        }
    }
    assert_eq!(app::titolo_finestra(), format!("Master Organizer {}", organizer_core::VERSIONE));
}

#[test]
fn icona_valida() {
    let i = icona().unwrap();
    assert_eq!((i.width, i.height), (512, 512));
    assert_eq!(i.rgba.len(), 512 * 512 * 4);
}
