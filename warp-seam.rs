#[cfg(feature = "bench-support")]
impl D3D11Renderer {
    // Only the opaque vertex shader differs. Redraw with the original bytecode on
    // this device, using exactly the same primitive and atlas contents.
    pub(crate) fn baseline_frame(
        &mut self,
        scene: &Scene,
        clear: [f32; 4],
    ) -> Result<gpui::BgraImage> {
        let device = &self.devices.as_ref().context("missing devices")?.device;
        let old =
            create_vertex_shader(device, include_bytes!("target/occlusion/reference-vs.cso"))?;
        let current = std::mem::replace(&mut self.pipelines.opaque_quad_pipeline.vertex, old);
        let result = self.render_region(scene, clear, None);
        self.pipelines.opaque_quad_pipeline.vertex = current;
        result?;
        self.read_render_target(WindowBackgroundAppearance::Opaque)
    }

    // Only in the untimed LoomDesktop verification DLL. Read both images as raw BGRA.
    fn verify_back_buffer(&mut self, scene: &Scene, clear: [f32; 4]) -> Result<()> {
        let specs = self.gpu_specs()?;
        anyhow::ensure!(specs.is_software_emulated, "expected WARP");
        let raw = WindowBackgroundAppearance::Opaque;
        let actual = self.read_render_target(raw)?;
        let expected = self.baseline_frame(scene, clear)?;
        if actual != expected {
            let at = actual
                .pixels()
                .iter()
                .zip(expected.pixels())
                .position(|(a, b)| a != b);
            eprintln!(
                "WARP mismatch: {}x{}, first differing pixel {at:?}",
                self.width, self.height
            );
            anyhow::bail!("partial frame differs from full redraw");
        }
        eprintln!(
            "WARP matched: {}x{} {}",
            self.width, self.height, specs.device_name
        );
        Ok(())
    }

    // Compare raw premultiplied BGRA immediately before the actual flip.
    pub fn snapshot_and_present(
        &mut self,
        scene: &Scene,
        background: WindowBackgroundAppearance,
    ) -> Result<gpui::BgraImage> {
        self.render(scene, clear_color(background))?;
        let image = self.read_render_target(WindowBackgroundAppearance::Opaque)?;
        self.present()?;
        Ok(image)
    }

    pub(crate) fn swap_outputs(&mut self, other: &mut Self) {
        std::mem::swap(&mut self.resources, &mut other.resources);
    }

    // Wait once per run, with a single-pixel copy rather than a full frame readback.
    pub(crate) fn sync_probe(&self) -> Result<()> {
        use windows::Win32::Graphics::Direct3D11::D3D11_BOX;
        let devices = self.devices.as_ref().context("missing devices")?;
        let ctx = &devices.device_context;
        let src = self
            .resources
            .as_ref()
            .and_then(|r| r.render_target.as_ref())
            .context("missing target")?;
        let desc = D3D11_TEXTURE2D_DESC {
            Width: 1,
            Height: 1,
            MipLevels: 1,
            ArraySize: 1,
            Format: RENDER_TARGET_FORMAT,
            SampleDesc: DXGI_SAMPLE_DESC {
                Count: 1,
                Quality: 0,
            },
            Usage: D3D11_USAGE_STAGING,
            CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32,
            ..Default::default()
        };
        let mut temp = None;
        let src_box = D3D11_BOX {
            right: 1,
            bottom: 1,
            back: 1,
            ..Default::default()
        };
        let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
        // SAFETY: both textures are nonempty BGRA targets on this device. All output slots
        // live through their calls, and a successful mapping is immediately unmapped.
        unsafe {
            devices
                .device
                .CreateTexture2D(&desc, None, Some(&mut temp))?;
            let temp = temp.context("staging texture")?;
            ctx.CopySubresourceRegion(&temp, 0, 0, 0, 0, src, 0, Some(&src_box));
            ctx.Map(&temp, 0, D3D11_MAP_READ, 0, Some(&mut mapped))?;
            ctx.Unmap(&temp, 0);
        }
        self.check_device()
    }
}
