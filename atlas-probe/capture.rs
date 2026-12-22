impl D3D11Renderer {
    fn capture_atlas(&self) -> Result<()> {
        use std::sync::atomic::{AtomicUsize, Ordering};
        static DRAW: AtomicUsize = AtomicUsize::new(0);
        let Some(folder) = std::env::var_os("PROBE_FRAMES") else {
            return Ok(());
        };
        let draw = DRAW.fetch_add(1, Ordering::Relaxed) + 1;
        let specs = self.gpu_specs()?;
        anyhow::ensure!(specs.is_software_emulated == std::env::var_os("PROBE_HARDWARE").is_none());
        let image = self.read_render_target(WindowBackgroundAppearance::Opaque)?;
        let file = std::path::Path::new(&folder).join(format!("{draw}.bgra"));
        if std::env::var_os("PROBE_COMPARE").is_some() {
            let original = std::fs::read(file)?;
            anyhow::ensure!(original == image.as_bytes(), "BGRA mismatch on draw {draw}");
        } else {
            anyhow::ensure!(!file.exists(), "refusing to replace an existing reference");
            std::fs::write(file, image.as_bytes())?;
        }
        self.atlas.log_pages(draw);
        eprintln!(
            "Draw {draw} {} {} {}",
            self.width, self.height, specs.device_name
        );
        Ok(())
    }
}
