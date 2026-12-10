//! The simulated add-ons' icons (HeliOS `docs/addons.md` 4.1): drawn here, one of each case the app shows.
//!
//! - `every-part`: an SVG and a dark SVG, a bar per minor version, so an update or a rollback has another hash;
//! - `own-ui`: a PNG and no dark one (a dark theme shows the light one);
//! - the showcase's (`pipeline-slots`, `match-recorder`, `tag-logger`): an SVG each;
//! - the others: none (the app's own default);
//! - [`after_iend`]: a PNG with bytes after its end, which HeliOS refuses.

/// The icons of add-on `name` at `version`: `(manifest key, file name, bytes)`, in the order the package holds them.
#[must_use]
pub fn of(name: &str, version: &str) -> Vec<(&'static str, &'static str, Vec<u8>)> {
    match name {
        "every-part" => {
            let minor = version
                .split('.')
                .nth(1)
                .and_then(|m| m.parse::<u32>().ok())
                .unwrap_or(0);
            vec![
                ("icon", "icon.svg", bars(minor, "#1f6feb").into_bytes()),
                (
                    "icon-dark",
                    "icon-dark.svg",
                    bars(minor, "#79c0ff").into_bytes(),
                ),
            ]
        }
        "own-ui" => vec![("icon", "icon.png", png(32, 32))],
        "pipeline-slots" => showcase(
            "#58a6ff",
            r##"<rect x="3" y="4" width="18" height="4" rx="1"/><rect x="3" y="10" width="18" height="4" rx="1"/><rect x="3" y="16" width="11" height="4" rx="1"/>"##,
        ),
        "match-recorder" => showcase(
            "#f85149",
            r##"<circle cx="12" cy="12" r="5"/><path d="M12 2a10 10 0 1 0 0 20a10 10 0 1 0 0-20zm0 2a8 8 0 1 1 0 16a8 8 0 1 1 0-16z"/>"##,
        ),
        // With no version of the showcase it has no icon: the test packages install it without one.
        "tag-logger" if version == "1.0.3" => showcase(
            "#3fb950",
            r##"<path d="M3 3h18v18h-18zM5 5v14h14v-14z" fill-rule="evenodd"/><rect x="7" y="7" width="4" height="4"/><rect x="13" y="13" width="4" height="4"/><rect x="13" y="7" width="4" height="2"/>"##,
        ),
        _ => Vec::new(),
    }
}

/// One SVG icon of `shapes` in `color`.
fn showcase(color: &str, shapes: &str) -> Vec<(&'static str, &'static str, Vec<u8>)> {
    let svg = format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><g fill="{color}">{shapes}</g></svg>"##
    );
    vec![("icon", "icon.svg", svg.into_bytes())]
}

/// A rounded square with `count` bars (at least one), in `color`.
fn bars(count: u32, color: &str) -> String {
    let mut out = format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><rect x="2" y="2" width="20" height="20" rx="4" fill="none" stroke="{color}" stroke-width="2"/>"##
    );
    for i in 0..count.clamp(1, 4) {
        let x = 6 + i * 4;
        out.push_str(&format!(
            r##"<rect x="{x}" y="8" width="2" height="9" fill="{color}"/>"##
        ));
    }
    out.push_str("</svg>");
    out
}

/// A `w` by `h` PNG: a green disc on clear, its data stored (deflate without compression), every CRC right.
#[must_use]
pub fn png(w: u32, h: u32) -> Vec<u8> {
    let mut raw = Vec::with_capacity(((w * 4 + 1) * h) as usize);
    let (cx, cy, r) = (w as f32 / 2.0, h as f32 / 2.0, w.min(h) as f32 * 0.4);
    for y in 0..h {
        raw.push(0); // no filter
        for x in 0..w {
            let (dx, dy) = (x as f32 + 0.5 - cx, y as f32 + 0.5 - cy);
            if dx * dx + dy * dy <= r * r {
                raw.extend_from_slice(&[0x2d, 0xa4, 0x4e, 0xff]);
            } else {
                raw.extend_from_slice(&[0, 0, 0, 0]);
            }
        }
    }
    let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
    let mut ihdr = Vec::new();
    ihdr.extend_from_slice(&w.to_be_bytes());
    ihdr.extend_from_slice(&h.to_be_bytes());
    ihdr.extend_from_slice(&[8, 6, 0, 0, 0]);
    chunk(&mut out, b"IHDR", &ihdr);
    chunk(&mut out, b"IDAT", &zlib_stored(&raw));
    chunk(&mut out, b"IEND", &[]);
    out
}

/// A PNG icon with bytes after its IEND: HeliOS refuses it ("data after the PNG's end (IEND)").
#[must_use]
pub fn after_iend() -> Vec<u8> {
    let mut bytes = png(16, 16);
    bytes.extend_from_slice(b"<script>not part of an icon</script>");
    bytes
}

fn chunk(out: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]) {
    out.extend_from_slice(&u32::try_from(data.len()).unwrap_or(u32::MAX).to_be_bytes());
    let start = out.len();
    out.extend_from_slice(kind);
    out.extend_from_slice(data);
    let crc = crc32(&out[start..]);
    out.extend_from_slice(&crc.to_be_bytes());
}

fn zlib_stored(data: &[u8]) -> Vec<u8> {
    let mut out = vec![0x78, 0x01];
    let mut blocks = data.chunks(65_535).peekable();
    if blocks.peek().is_none() {
        out.extend_from_slice(&[1, 0, 0, 0xff, 0xff]);
    }
    while let Some(block) = blocks.next() {
        out.push(u8::from(blocks.peek().is_none()));
        let len = u16::try_from(block.len()).unwrap_or(u16::MAX);
        out.extend_from_slice(&len.to_le_bytes());
        out.extend_from_slice(&(!len).to_le_bytes());
        out.extend_from_slice(block);
    }
    let (mut a, mut b) = (1u32, 0u32);
    for &byte in data {
        a = (a + u32::from(byte)) % 65_521;
        b = (b + a) % 65_521;
    }
    out.extend_from_slice(&((b << 16) | a).to_be_bytes());
    out
}

fn crc32(data: &[u8]) -> u32 {
    let mut crc = !0u32;
    for &byte in data {
        crc ^= u32::from(byte);
        for _ in 0..8 {
            crc = if crc & 1 == 1 {
                (crc >> 1) ^ 0xedb8_8320
            } else {
                crc >> 1
            };
        }
    }
    !crc
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_icons_pass_helios_rules_and_the_one_past_its_end_is_refused() {
        for name in ["every-part", "own-ui"] {
            for (_, file, bytes) in of(name, "0.2.0") {
                assert!(
                    helios_addons::icon::check(file, &bytes).is_ok(),
                    "{name} {file}"
                );
            }
        }
        assert_ne!(
            of("every-part", "0.1.0")[0].2,
            of("every-part", "0.2.0")[0].2
        );
        let refused = helios_addons::icon::check("icon.png", &after_iend()).unwrap_err();
        assert!(
            refused.contains("data after the PNG's end (IEND)"),
            "{refused}"
        );
    }

    #[test]
    fn the_png_has_the_crc_of_a_known_chunk() {
        // CRC-32 of "IEND" with no data: ae426082.
        assert_eq!(crc32(b"IEND"), 0xae42_6082);
    }
}
