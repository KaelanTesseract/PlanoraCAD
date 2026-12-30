//! Start mit OpenGL: ohne Kantenglättung statt mit schwarzem Fenster.
//!
//! Mit Kantenglättung legt egui-wgpu 0.37 die Tiefe als mehrfach abgetastete Textur an, die auch
//! lesbar ist. wgpu-hal 30.0 meldet sie bei OpenGL mit dem falschen Ziel an
//! (`glTexStorage2DMultisample` mit `GL_TEXTURE_2D`), die Textur bekommt keinen Speicher, und
//! jeder Zeichenbefehl scheitert – ohne Meldung, das ganze Fenster bleibt schwarz.
//!
//! Welche Schnittstelle der Rechner nimmt, steht erst fest, wenn eframe die Grafikkarte gewählt
//! hat; die Kantenglättung muss vorher feststehen. Fällt die Wahl auf OpenGL, bricht der erste
//! Versuch darum vor dem ersten Bild ab, und ein zweiter läuft ohne Kantenglättung.

use eframe::egui_wgpu::WgpuSetup;
use eframe::{AppCreator, CreationContext, NativeOptions, wgpu};
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

/// Muss dieser Start ohne Kantenglättung wiederholt werden?
fn needs_retry(backend: wgpu::Backend, multisampling: u16) -> bool {
    backend == wgpu::Backend::Gl && multisampling > 1
}

/// Wie [`eframe::run_native`]; mit OpenGL ohne Kantenglättung (siehe Moduldoku).
pub fn run(name: &str, mut options: NativeOptions, create: AppCreator<'_>) -> eframe::Result {
    let gl = Arc::new(AtomicBool::new(false));
    if let WgpuSetup::CreateNew(setup) = &mut options.wgpu_options.wgpu_setup {
        let standard = Arc::clone(&setup.device_descriptor);
        let gl = Arc::clone(&gl);
        let samples = options.multisampling;
        setup.device_descriptor = Arc::new(move |adapter| {
            let mut descriptor = standard(adapter);
            // Nur im ersten Versuch; im zweiten steht das Zeichen schon.
            if needs_retry(adapter.get_info().backend, samples) && !gl.swap(true, Ordering::Relaxed)
            {
                // Kein Gerät kann das: Der Versuch endet hier, noch ohne Bild und ohne App.
                descriptor.required_limits.max_texture_dimension_2d = u32::MAX;
            }
            descriptor
        });
    }
    // Der erste Versuch darf die App nicht mitnehmen.
    let create = Rc::new(RefCell::new(Some(create)));
    let attempt = |options: NativeOptions| {
        let create = Rc::clone(&create);
        let run = move |cc: &CreationContext<'_>| {
            let create = create.borrow_mut().take().ok_or("app already created")?;
            create(cc)
        };
        eframe::run_native(name, options, Box::new(run))
    };
    let first = attempt(options.clone());
    if first.is_err() && gl.load(Ordering::Relaxed) {
        crate::diag::warn("OpenGL: starting without multisampling");
        planora_render::gpu::set_msaa_samples(1);
        options.multisampling = 0;
        return attempt(options);
    }
    first
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_opengl_with_multisampling_starts_again() {
        assert!(needs_retry(wgpu::Backend::Gl, 4));
        assert!(!needs_retry(wgpu::Backend::Gl, 0));
        for b in [
            wgpu::Backend::Vulkan,
            wgpu::Backend::Dx12,
            wgpu::Backend::Metal,
        ] {
            assert!(!needs_retry(b, 4), "{b:?}");
        }
    }
}
