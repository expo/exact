#[path = "activation.rs"]
pub mod activation;

/// An import map with zeros for its modules' hashes, whose compressed length varies by chance.
fn unnamed(map: &str) -> String {
    let hashes = ["/regions/", "sha256-"].map(|mark| map.split(mark).skip(1));
    let blank = "0".repeat(43);
    let blanked = |out: String, tail: &str| out.replace(&tail[..43], &blank);
    hashes.into_iter().flatten().fold(map.to_owned(), blanked)
}

pub fn script_sizes(html: &str) -> Vec<u64> {
    let scripts = html
        .split("<script")
        .skip(1)
        .map(|tag| {
            let (_, body) = tag.split_once('>').unwrap();
            body.split_once("</script>").unwrap().0
        })
        .filter(|body| !body.is_empty());
    scripts
        .map(|script| {
            let map = script.starts_with("{\"imports\"").then(|| unnamed(script));
            let script = map.as_deref().unwrap_or(script);
            let encoder = brotlic::BrotliEncoderOptions::new()
                .quality(brotlic::Quality::best())
                .window_size(brotlic::WindowSize::new(22).unwrap())
                .build()
                .unwrap();
            std::io::copy(
                &mut brotlic::CompressorReader::with_encoder(encoder, script.as_bytes()),
                &mut std::io::sink(),
            )
            .unwrap()
        })
        .collect()
}

pub fn script_failures(name: &str, sizes: &[u64], ceilings: &[u64]) -> Vec<String> {
    let mut failures = Vec::new();
    if sizes.len() > ceilings.len() {
        failures.push(format!(
            "{name}: {} scripts exceed the {} recorded",
            sizes.len(),
            ceilings.len()
        ));
    }
    for (index, (&size, &ceiling)) in sizes.iter().zip(ceilings).enumerate() {
        if size > ceiling {
            failures.push(format!(
                "{name}: script {} uses {size} B Brotli, limit {ceiling} B",
                index + 1
            ));
        }
    }
    failures
}
