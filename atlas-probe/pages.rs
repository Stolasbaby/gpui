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
                use windows::core::Interface;
                let view = page.view[0].as_ref().expect("missing atlas SRV");
                // SAFETY: the live view owns its resource and the output is writable.
                unsafe {
                    view.GetResource()
                        .unwrap()
                        .cast::<ID3D11Texture2D>()
                        .unwrap()
                        .GetDesc(&mut desc)
                };
                let bpp = match desc.Format {
                    DXGI_FORMAT_R8_UNORM => 1,
                    DXGI_FORMAT_B8G8R8A8_UNORM | DXGI_FORMAT_R8G8B8A8_UNORM => 4,
                    _ => panic!("unexpected page format"),
                };
                let bytes = desc.Width as usize * desc.Height as usize * bpp;
                assert_eq!(self.texture_bytes(page.id), bytes);
                assert_eq!(page.allocator.iter().count(), page.live_atlas_keys as usize);
                let logical = page.allocator.size();
                assert_eq!(logical.width as u32, desc.Width);
                if logical.height as u32 != desc.Height {
                    assert!(!page.dedicated && !page.is_image);
                    assert_eq!(logical, etagere::Size::new(512, 512));
                    assert_eq!(desc.Height, 128);
                }
                let used = page.allocator.allocated_space() as usize * bpp;
                let rows = page
                    .allocator
                    .iter()
                    .map(|a| a.rectangle.max.y)
                    .max()
                    .unwrap_or(0);
                eprintln!(
                    "Page {frame} {:?} {} {} {} {} {} {bytes} {used} {rows} {} {}",
                    page.id.kind,
                    page.id.index,
                    page.is_image,
                    page.dedicated,
                    desc.Width,
                    desc.Height,
                    page.live_atlas_keys,
                    logical.height
                );
            }
        }
    }
}
