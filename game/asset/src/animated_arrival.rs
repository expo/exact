//! Optional version-2 and version-3 admission; ordinary arrival keeps its
//! version-1 reader.

use super::*;
use crate::animation::AnimatedModel;
use crate::model::ModelRecord;
use crate::morph::MorphModel;

#[inline(always)]
fn animated(bytes: &[u8]) -> Result<ModelRecord<'_>, Refused> {
    AnimatedModel::read(bytes).map(|m| m.geometry)
}

fn morphed(bytes: &[u8]) -> Result<ModelRecord<'_>, Refused> {
    if bytes.get(5) == Some(&3) {
        MorphModel::read(bytes).map(|m| m.motion.geometry)
    } else {
        animated(bytes)
    }
}

impl Arrival {
    /// Admits model versions 1 and 2 with digest, catalogue and dependency checks.
    /// Only animation producers choose this entry.
    pub fn animated_record(&mut self, digest: u64, bytes: Vec<u8>) -> Result<(), Missed> {
        self.model_versions(digest, bytes, animated)
    }

    /// [`Self::animated_record`] that also admits models with morph targets, for
    /// the producers that draw them.
    pub fn morphed_record(&mut self, digest: u64, bytes: Vec<u8>) -> Result<(), Missed> {
        self.model_versions(digest, bytes, morphed)
    }

    fn model_versions(
        &mut self,
        digest: u64,
        bytes: Vec<u8>,
        read: impl Fn(&[u8]) -> Result<ModelRecord<'_>, Refused>,
    ) -> Result<(), Missed> {
        let waits = |w: &Wanted| w.entry.digest == digest && w.bytes.is_none();
        let rows: Vec<usize> = (self.at..self.wanted.len())
            .filter(|&i| waits(&self.wanted[i]))
            .collect();
        let Some(&first) = rows.first() else {
            return Ok(());
        };
        let refused = |why| (why, self.wanted[first].entry.handle);
        let mut h = Hasher::new();
        h.bytes(&bytes);
        if h.finish() != digest && !self.seeds.has(ReadSeed::DigestUnchecked) {
            return Err(refused(Refused::Digest));
        }
        if self.model_reader.is_some() {
            return self.animated_model_record(&rows, bytes, read);
        }
        let p = record::opened(&bytes, Seeded::default()).map_err(refused)?;
        let mut visits = p.data(Seeded::default()).map_err(refused)?;
        let shelf = self.shelf.0.borrow();
        let c = Catalogue::checked(&shelf.catalogue).ok_or(refused(Refused::Unlike))?;
        for &i in &rows {
            let e = &self.wanted[i].entry;
            visits += alike(&c, e, &p, bytes.len()).ok_or((Refused::Unlike, e.handle))?;
        }
        drop(shelf);
        self.visits += visits;
        for &i in &rows {
            self.wanted[i].bytes = Some(bytes.clone());
        }
        Ok(())
    }

    fn animated_model_record(
        &mut self,
        rows: &[usize],
        bytes: Vec<u8>,
        read: impl Fn(&[u8]) -> Result<ModelRecord<'_>, Refused>,
    ) -> Result<(), Missed> {
        let first = self.wanted[rows[0]].entry;
        let refused = |why| (why, first.handle);
        let mut dependencies = Vec::new();
        let (size, cells, visits) = match first.kind {
            crate::Kind::Model => {
                let m = read(&bytes).map_err(refused)?;
                let n = m.counts();
                let shelf = self.shelf.0.borrow();
                let c = Catalogue::checked(&shelf.catalogue).ok_or(refused(Refused::Unlike))?;
                dependencies = model_pictures(&m, &c).map_err(refused)?;
                (
                    [n[0], n[1]],
                    crate::Cells::Grid([n[2], n[3]]),
                    u64::from(n[0]) + u64::from(n[1]),
                )
            }
            crate::Kind::ModelPicture => {
                let p = crate::model_picture::Mips::read(&bytes).map_err(refused)?;
                if first.border != u32::from(p.srgb) || first.keepers != p.encoding as u32 {
                    return Err(refused(Refused::Unlike));
                }
                ([p.size; 2], crate::Cells::Grid([p.levels(), 1]), 0)
            }
            _ => return Err(refused(Refused::Kind)),
        };
        for &i in rows {
            let e = self.wanted[i].entry;
            if e.kind != first.kind
                || e.border != first.border
                || e.keepers != first.keepers
                || e.size != size
                || e.cells != cells
                || e.bytes as usize != bytes.len()
            {
                return Err((Refused::Unlike, e.handle));
            }
        }
        self.visits += visits;
        for &i in rows {
            self.wanted[i].bytes = Some(bytes.clone());
        }
        for entry in dependencies {
            let key = |e: &Entry| (e.kind != crate::Kind::Model, e.handle);
            if let Err(i) = self
                .wanted
                .binary_search_by(|w| key(&w.entry).cmp(&key(&entry)))
            {
                self.wanted.insert(i, Wanted { entry, bytes: None });
            }
        }
        Ok(())
    }
}
