use super::{numbers, Path, Raster};
use std::{
    fs::File,
    io,
    os::windows::{ffi::OsStrExt, io::AsRawHandle},
};
use windows_sys::Win32::System::{
    Diagnostics::Debug::{ImageEnumerateCertificates, CERT_SECTION_TYPE_ANY},
    LibraryLoader::{BeginUpdateResourceW, EndUpdateResourceW, UpdateResourceW},
};

// VERSIONINFO nodes count their size in bytes and text values in UTF-16 units.
// Values and children start on four-byte boundaries.
fn block(key: &str, text: bool, value: &[u8], children: &[Vec<u8>]) -> Vec<u8> {
    let len = if text { value.len() / 2 } else { value.len() };
    let mut bytes = [0u16, len as u16, text as u16]
        .map(u16::to_le_bytes)
        .concat();
    bytes.extend(wide(key));
    for part in std::iter::once(value).chain(children.iter().map(Vec::as_slice)) {
        bytes.resize(bytes.len().next_multiple_of(4), 0);
        bytes.extend(part);
    }
    let size = bytes.len() as u16;
    bytes[..2].copy_from_slice(&size.to_le_bytes());
    bytes
}

fn wide(text: &str) -> Vec<u8> {
    text.encode_utf16()
        .chain([0])
        .flat_map(u16::to_le_bytes)
        .collect()
}

fn version_info(version: &str) -> Result<Vec<u8>, String> {
    let [ms, ls] = numbers(version)?;
    // VS_FIXEDFILEINFO for a Win32 application.
    let fixed = [
        0xfeef04bd, 0x10000, ms, ls, ms, ls, 0x3f, 0, 0x40004, 1, 0, 0, 0,
    ];
    let value = wide(version);
    let fields = ["FileVersion", "ProductVersion"].map(|key| block(key, true, &value, &[]));
    let table = block("040904B0", true, &[], &fields);
    let strings = block("StringFileInfo", true, &[], &[table]);
    let translation = block("Translation", false, &[9, 4, 0xb0, 4], &[]);
    let vars = block("VarFileInfo", true, &[], &[translation]);
    Ok(block(
        "VS_VERSION_INFO",
        false,
        &fixed.map(u32::to_le_bytes).concat(),
        &[strings, vars],
    ))
}

type Resource = (usize, usize, Vec<u8>);

fn icons(image: Raster, resources: &mut Vec<Resource>) -> Result<(), String> {
    let pixels = image::RgbaImage::from_raw(image.width, image.height, image.rgba).unwrap();
    let sizes = [16, 32, 48, 256];
    // GRPICONDIR entries point to RT_ICON ids. A zero dimension means 256.
    let mut group = vec![0, 0, 1, 0, sizes.len() as u8, 0];
    for (index, size) in sizes.into_iter().enumerate() {
        let id = index + 1;
        let scaled = image::imageops::thumbnail(&pixels, size, size);
        let mut data = Vec::new();
        {
            let mut encoder = png::Encoder::new(&mut data, size, size);
            encoder.set_color(png::ColorType::Rgba);
            encoder
                .write_header()
                .and_then(|mut w| w.write_image_data(&scaled))
                .map_err(|e| format!("Windows icon: {e}"))?;
        }
        group.extend([size as u8, size as u8, 0, 0, 1, 0, 32, 0]);
        group.extend((data.len() as u32).to_le_bytes());
        group.extend((id as u16).to_le_bytes());
        resources.push((3, id, data));
    }
    resources.push((14, 1, group));
    Ok(())
}

fn unsigned(program: &Path) -> Result<(), String> {
    let file = File::open(program).map_err(|e| e.to_string())?;
    let mut count = 0;
    // SAFETY: the file stays open and the call only writes the count.
    if unsafe {
        ImageEnumerateCertificates(
            file.as_raw_handle(),
            CERT_SECTION_TYPE_ANY as u16,
            &mut count,
            std::ptr::null_mut(),
            0,
        )
    } == 0
    {
        return Err(format!(
            "Cannot check the Windows runner for signatures: {}",
            io::Error::last_os_error()
        ));
    }
    if count != 0 {
        return Err("Use an unsigned Windows runner. Sign the app after building it with its icon and version.".into());
    }
    Ok(())
}

pub(in crate::ops::windows) fn write(
    program: &Path,
    version: Option<&str>,
    icon: Option<Raster>,
) -> Result<(), String> {
    let mut resources = Vec::new();
    if let Some(version) = version {
        resources.push((16, 1, version_info(version)?));
    }
    if let Some(icon) = icon {
        icons(icon, &mut resources)?;
    }
    if resources.is_empty() {
        return Ok(());
    }
    unsigned(program)?;
    let path: Vec<_> = program.as_os_str().encode_wide().chain([0]).collect();
    let error = || {
        format!(
            "Cannot write Windows app resources: {}",
            io::Error::last_os_error()
        )
    };
    // SAFETY: the path is terminated. Numeric resource ids fit in 16 bits.
    // All buffers live through the single commit or discard of this handle.
    unsafe {
        let handle = BeginUpdateResourceW(path.as_ptr(), 0);
        if handle.is_null() {
            return Err(error());
        }
        for (kind, id, bytes) in &resources {
            if UpdateResourceW(
                handle,
                *kind as _,
                *id as _,
                0x409,
                bytes.as_ptr().cast(),
                bytes.len() as u32,
            ) == 0
            {
                let why = error();
                EndUpdateResourceW(handle, 1);
                return Err(why);
            }
        }
        if EndUpdateResourceW(handle, 0) == 0 {
            return Err(error());
        }
    }
    Ok(())
}

#[test]
fn explorer_reads_the_version_and_icon_from_the_staged_program() {
    use std::{fs, process::Command};
    let dir = tempfile::tempdir().unwrap();
    let program = dir.path().join("Meter.exe");
    let icon = exact_linux_api::Raster {
        width: 32,
        height: 32,
        rgba: [23, 101, 189, 255].repeat(32 * 32),
    };
    for version in ["1.0.0", "2.3.4"] {
        fs::copy(std::env::current_exe().unwrap(), &program).unwrap();
        write(&program, Some(version), Some(icon.clone())).unwrap();
        let output = Command::new("powershell.exe")
            .args([
                "-NoProfile",
                "-NonInteractive",
                "-Command",
                r#"
                $ErrorActionPreference = 'Stop'
                $v = (Get-Item -LiteralPath $env:PROGRAM_PATH).VersionInfo
                $v.FileVersion
                $v.ProductVersion
                $v.FileVersionRaw.ToString()
                $v.ProductVersionRaw.ToString()
                Add-Type -AssemblyName System.Drawing
                $icon = [Drawing.Icon]::ExtractAssociatedIcon($env:PROGRAM_PATH)
                $icon.ToBitmap().GetPixel(16,16).Name
            "#,
            ])
            .env("PROGRAM_PATH", &program)
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        assert_eq!(
            String::from_utf8(output.stdout)
                .unwrap()
                .lines()
                .collect::<Vec<_>>(),
            [
                version,
                version,
                &format!("{version}.0"),
                &format!("{version}.0"),
                "ff1765bd"
            ]
        );
    }
}
