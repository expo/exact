//! One sealed Direct3D record per module key, all of one shader model, framed as the Vulkan file is.
use super::*;
use crate::dxil::{BakedDxilShader, ShaderModel};

const DXIL_MAGIC: [u8; 8] = *b"EXDXMNF1";
fields!(BakedDxilShader {
    manifest_sha256,
    reflection,
    vertex_layouts,
    interfaces,
    containers
});

fn ordered(entries: &[BakedDxilShader]) -> Result<(), String> {
    if entries
        .windows(2)
        .any(|p| p[0].reflection.key >= p[1].reflection.key)
    {
        return Err("duplicate or reordered DXIL shader key; fix: rebuild the bundle".into());
    }
    for e in entries {
        let mut identities = std::collections::BTreeSet::new();
        if e.reflection.entries.is_empty()
            || e.reflection
                .entries
                .iter()
                .any(|entry| !identities.insert((entry.stage as u8, &entry.name)))
        {
            return Err(
                "duplicate or empty DXIL shader entry identity; fix: rebuild the bundle".into(),
            );
        }
        e.verify()?;
    }
    Ok(())
}

fn model(entries: &[BakedDxilShader]) -> Result<ShaderModel, String> {
    let mut models = entries.iter().map(BakedDxilShader::model);
    let first = models.next().unwrap_or(Ok(ShaderModel::V6_0))?;
    match models.all(|model| model == Ok(first)) {
        true => Ok(first),
        false => Err("several shader models in one DXIL manifest; fix: bake one for each".into()),
    }
}

pub fn encode_dxil_manifest(entries: &[BakedDxilShader]) -> Result<Vec<u8>, String> {
    ordered(entries)?;
    let mut w = Writer::default();
    DXIL_MAGIC.put(&mut w);
    w.blob(model(entries)?.abi().as_bytes());
    w.elements(entries);
    Ok(w.bytes)
}

/// Verifies framing, order, seals and each container's signature digest.
pub fn decode_dxil_manifest(bytes: &[u8]) -> Result<Vec<BakedDxilShader>, String> {
    fn read(r: &mut Reader<'_>) -> Read<(ShaderModel, Vec<BakedDxilShader>)> {
        if <[u8; 8]>::get(r)? != DXIL_MAGIC {
            return Err("invalid DXIL manifest magic");
        }
        let abi = r.blob()?;
        let known = [ShaderModel::V5_0, ShaderModel::V6_0];
        let Some(model) = known.into_iter().find(|m| m.abi().as_bytes() == abi) else {
            return Err("unsupported DXIL shader ABI; fix: rebake the shader bundle");
        };
        let entries = r.list()?;
        if !r.0.is_empty() {
            return Err("extended DXIL manifest file");
        }
        Ok((model, entries))
    }
    let (named, entries) =
        read(&mut Reader(bytes)).map_err(|e| e.replace("Metal manifest", "DXIL manifest"))?;
    ordered(&entries)?;
    if model(&entries)? != named && !entries.is_empty() {
        return Err("DXIL manifest of another shader model than it names; fix: rebake".into());
    }
    Ok(entries)
}
