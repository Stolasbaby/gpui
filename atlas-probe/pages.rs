impl DirectXAtlas {
    pub(crate) fn log_pages(&self, frame: usize) {
        let state = self.state.borrow();
        for list in [
            &state.backend.monochrome_textures,
            &state.backend.polychrome_textures,
            &state.backend.subpixel_textures,
        ] {
            for page in list.textures.iter().flatten() {
                let mut desc = D3D11_TEXTURE2D_DESC::default();
                // SAFETY: the texture is live and the output descriptor is writable.
                unsafe { page.texture.GetDesc(&mut desc) };
                let bytes =
                    desc.Width as usize * desc.Height as usize * page.bytes_per_pixel as usize;
                assert_eq!(page.byte_size, bytes);
                let used =
                    page.allocator.allocated_space() as usize * page.bytes_per_pixel as usize;
                let rows = page
                    .allocator
                    .iter()
                    .map(|a| a.rectangle.max.y)
                    .max()
                    .unwrap_or(0);
                eprintln!(
                    "Page {frame} {:?} {} {} {} {} {} {bytes} {used} {rows} {}",
                    page.id.kind,
                    page.id.index,
                    page.is_image,
                    page.dedicated,
                    desc.Width,
                    desc.Height,
                    page.live_atlas_keys
                );
            }
        }
    }
}
