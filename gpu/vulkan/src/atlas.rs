use super::*;
use resources::{Texture as ImageTexture, TextureImage};

impl<M: Mode> GraphicsQueue<M> {
    /// Create a sampled Depth32Float attachment. None selects zeroed dense storage.
    pub fn create_depth_atlas(
        &mut self,
        handle: Handle<Texture>,
        size: Size,
        budget: usize,
    ) -> Result<Option<Size>, String> {
        self.heed();
        #[cfg(target_os = "android")]
        if self.layer_memory.contains_key(&handle.index) {
            return Err("layer memory cannot back a depth atlas".into());
        }
        let desc = depth_atlas_texture(size);
        let frame = Frame {
            commands: vec![Command::CreateTexture(handle, desc.clone())],
            bytes: vec![],
        };
        let changes = self.check(&frame).map_err(|e| e.reason)?;
        let sparse = self
            .cx
            .sparse_depth_image(&desc, budget)
            .map_err(|e| self.stopped(0, e).reason)?;
        let texture = match sparse {
            Some(image) => ImageTexture {
                raw: TextureImage::Allocated(image),
                desc,
                levels: 1,
            },
            None => ImageTexture::new(&self.cx, &desc, 1, false, None)
                .map_err(|e| self.stopped(0, e).reason)?,
        };
        let tile = texture
            .raw
            .allocated()
            .pages
            .as_ref()
            .map(|p| p.pages.borrow().state.tile_size());
        let mut staged = Objects::default();
        staged.insert(
            (Kind::Texture as u32, handle.index),
            Object::Texture(Rc::new(texture)),
        );
        self.atlas_work(&frame, staged)?;
        self.table.commit(changes);
        Ok(tile)
    }

    /// Replace the working set synchronously. Surviving tiles keep their depth.
    pub fn set_atlas_tiles(
        &mut self,
        handle: Handle<Texture>,
        tiles: &[AtlasTile],
    ) -> Result<(), String> {
        self.update_atlas_tiles(handle, AtlasUpdate::Replace(tiles))
    }

    /// Update residency synchronously. New tiles start at zero.
    pub fn update_atlas_tiles(
        &mut self,
        handle: Handle<Texture>,
        update: AtlasUpdate<'_>,
    ) -> Result<(), String> {
        self.heed();
        self.surface_live()?;
        if handle.generation != self.generation() {
            return Err("atlas generation is no longer live".into());
        }
        let Some(Object::Texture(t)) = self.objects.get(&(Kind::Texture as u32, handle.index))
        else {
            return Err("unknown atlas texture".into());
        };
        let texture = t.clone();
        let TextureImage::Allocated(image) = &texture.raw else {
            return Err("texture is not a sparse atlas".into());
        };
        let sparse = image
            .pages
            .as_ref()
            .ok_or("texture is not a sparse atlas")?;
        let mut old = sparse.pages.borrow_mut();
        let Some(state) = old.state.plan(update)? else {
            return Ok(());
        };

        let next = old.replace(state);
        // Internal zero uploads use the same depth aspect, layout tracking and
        // transfer belt as image copies. Public depth uploads remain invalid.
        let mut clear = Frame {
            commands: vec![],
            bytes: vec![],
        };
        for &tile in next.state.resident().difference(old.state.resident()) {
            let rect = next.state.region(tile).unwrap();
            let pitch = rect.width * 4;
            let length = pitch
                .checked_mul(rect.height)
                .ok_or("depth tile too large")?;
            clear
                .bytes
                .resize(clear.bytes.len().max(length as usize), 0);
            clear.commands.push(Command::WriteTexture(
                handle,
                rect,
                ByteRange { offset: 0, length },
                pitch,
                0,
            ));
        }
        let result = self
            .cx
            .bind_depth_pages(image, &old, &next, self.flight.back().map(|f| f.serial))
            .map_err(|e| self.stopped(0, e.into()).reason)
            .and_then(|()| self.atlas_work(&clear, Objects::default()));
        if let Err(reason) = result {
            // The driver may have applied only part of the binding delta.
            self.lose(reason.clone());
            return Err(reason);
        }
        *old = next;
        Ok(())
    }

    fn atlas_work(&mut self, frame: &Frame, staged: Objects) -> Result<(), String> {
        if frame.commands.is_empty() {
            return Ok(());
        }
        if let Err((refusal, submitted)) = self.submit_work(
            SubmissionId(0),
            frame,
            encode::Work::Commands,
            #[cfg(feature = "borrowed-presentation")]
            None,
            &staged,
            &mut legacy::Cache::default(),
        ) {
            if submitted {
                self.retired
                    .extend(staged.into_values().map(|o| (self.serial, o)));
            }
            return Err(refusal.reason);
        }
        self.objects.extend(staged);
        if let Err(e) = self.cx.wait(self.serial) {
            let reason = self.stopped(0, e.into()).reason;
            self.lose(reason.clone());
            return Err(reason);
        }
        self.settle();
        self.surface_live()
    }
}
