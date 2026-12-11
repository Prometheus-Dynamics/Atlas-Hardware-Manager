//! Reading and writing a binary glTF (GLB): its JSON, its one binary buffer, and the numbers its accessors hold.

use serde_json::{Value, json};

/// A GLB as its JSON document and its binary chunk.
#[derive(Debug)]
pub struct Glb {
    pub json: Value,
    pub bin: Vec<u8>,
}

const MAGIC: &[u8; 4] = b"glTF";
const JSON_CHUNK: u32 = 0x4E4F_534A;
const BIN_CHUNK: u32 = 0x004E_4942;

fn u32_at(bytes: &[u8], at: usize) -> Result<u32, String> {
    bytes
        .get(at..at + 4)
        .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
        .ok_or_else(|| "the GLB ends early".to_string())
}

/// Reads a GLB (version 2).
///
/// # Errors
/// When the bytes are not a GLB, or its chunks don't fit.
pub fn read(bytes: &[u8]) -> Result<Glb, String> {
    if bytes.get(..4) != Some(MAGIC.as_slice()) || u32_at(bytes, 4)? != 2 {
        return Err("not a GLB (version 2) file".into());
    }
    let mut at = 12;
    let mut json = None;
    let mut bin = Vec::new();
    while at + 8 <= bytes.len() {
        let len = u32_at(bytes, at)? as usize;
        let kind = u32_at(bytes, at + 4)?;
        let body = bytes
            .get(at + 8..at + 8 + len)
            .ok_or("a GLB chunk runs past the end")?;
        match kind {
            JSON_CHUNK => {
                json =
                    Some(serde_json::from_slice(body).map_err(|e| format!("the GLB's JSON: {e}"))?)
            }
            BIN_CHUNK if bin.is_empty() => bin = body.to_vec(),
            _ => {}
        }
        at += 8 + len;
    }
    Ok(Glb {
        json: json.ok_or("the GLB has no JSON chunk")?,
        bin,
    })
}

/// Writes a GLB from its JSON and binary chunk.
#[must_use]
pub fn write(glb: &Glb) -> Vec<u8> {
    let mut text = serde_json::to_vec(&glb.json).unwrap_or_default();
    while !text.len().is_multiple_of(4) {
        text.push(b' ');
    }
    let mut bin = glb.bin.clone();
    while !bin.len().is_multiple_of(4) {
        bin.push(0);
    }
    let total = 12 + 8 + text.len() + if bin.is_empty() { 0 } else { 8 + bin.len() };
    let mut out = Vec::with_capacity(total);
    out.extend_from_slice(MAGIC);
    out.extend_from_slice(&2u32.to_le_bytes());
    out.extend_from_slice(&u32::try_from(total).unwrap_or(u32::MAX).to_le_bytes());
    out.extend_from_slice(&u32::try_from(text.len()).unwrap_or(u32::MAX).to_le_bytes());
    out.extend_from_slice(&JSON_CHUNK.to_le_bytes());
    out.extend_from_slice(&text);
    if !bin.is_empty() {
        out.extend_from_slice(&u32::try_from(bin.len()).unwrap_or(u32::MAX).to_le_bytes());
        out.extend_from_slice(&BIN_CHUNK.to_le_bytes());
        out.extend_from_slice(&bin);
    }
    out
}

fn idx(v: &Value, key: &str) -> Option<usize> {
    v.get(key)
        .and_then(Value::as_u64)
        .and_then(|n| usize::try_from(n).ok())
}

impl Glb {
    fn array(&self, key: &str) -> &[Value] {
        self.json
            .get(key)
            .and_then(Value::as_array)
            .map_or(&[], Vec::as_slice)
    }

    /// Where an accessor's elements start, how far apart they are, and how many there are.
    fn layout(&self, accessor: usize, element: usize) -> Result<(usize, usize, usize), String> {
        let acc = self
            .array("accessors")
            .get(accessor)
            .ok_or("an accessor that is not there")?;
        let count = idx(acc, "count").ok_or("an accessor with no count")?;
        let view =
            idx(acc, "bufferView").ok_or("an accessor with no buffer view (sparse is not read)")?;
        let view = self
            .array("bufferViews")
            .get(view)
            .ok_or("a buffer view that is not there")?;
        let start = idx(view, "byteOffset").unwrap_or(0) + idx(acc, "byteOffset").unwrap_or(0);
        let stride = idx(view, "byteStride").unwrap_or(element);
        if count > 0 && start + stride * (count - 1) + element > self.bin.len() {
            return Err("an accessor runs past the buffer".into());
        }
        Ok((start, stride, count))
    }

    /// An accessor of three floats each (positions).
    ///
    /// # Errors
    /// When it isn't one, or runs past the buffer.
    pub fn vec3(&self, accessor: usize) -> Result<Vec<[f32; 3]>, String> {
        let acc = self
            .array("accessors")
            .get(accessor)
            .ok_or("an accessor that is not there")?;
        if acc.get("componentType").and_then(Value::as_u64) != Some(5126)
            || acc.get("type").and_then(Value::as_str) != Some("VEC3")
        {
            return Err("positions that are not three floats".into());
        }
        let (start, stride, count) = self.layout(accessor, 12)?;
        Ok((0..count)
            .map(|i| {
                let at = start + i * stride;
                let f = |k: usize| {
                    f32::from_le_bytes(
                        self.bin[at + 4 * k..at + 4 * k + 4]
                            .try_into()
                            .unwrap_or([0; 4]),
                    )
                };
                [f(0), f(1), f(2)]
            })
            .collect())
    }

    /// An index accessor (bytes, shorts or ints), as ints.
    ///
    /// # Errors
    /// When it isn't one, or runs past the buffer.
    pub fn indices(&self, accessor: usize) -> Result<Vec<u32>, String> {
        let acc = self
            .array("accessors")
            .get(accessor)
            .ok_or("an accessor that is not there")?;
        let size = match acc.get("componentType").and_then(Value::as_u64) {
            Some(5121) => 1,
            Some(5123) => 2,
            Some(5125) => 4,
            _ => return Err("indices that are not whole numbers".into()),
        };
        let (start, stride, count) = self.layout(accessor, size)?;
        Ok((0..count)
            .map(|i| {
                let b = &self.bin[start + i * stride..];
                match size {
                    1 => u32::from(b[0]),
                    2 => u32::from(u16::from_le_bytes([b[0], b[1]])),
                    _ => u32::from_le_bytes([b[0], b[1], b[2], b[3]]),
                }
            })
            .collect())
    }
}

/// A buffer being built: views and accessors appended as data is added.
#[derive(Debug, Default)]
pub struct Builder {
    pub bin: Vec<u8>,
    pub views: Vec<Value>,
    pub accessors: Vec<Value>,
}

impl Builder {
    fn view(&mut self, bytes: &[u8], target: u32) -> usize {
        while !self.bin.len().is_multiple_of(4) {
            self.bin.push(0);
        }
        self.views.push(json!({ "buffer": 0, "byteOffset": self.bin.len(), "byteLength": bytes.len(), "target": target }));
        self.bin.extend_from_slice(bytes);
        self.views.len() - 1
    }

    /// Positions, with the bounds glTF requires of them. Returns the accessor.
    pub fn positions(&mut self, positions: &[[f32; 3]]) -> usize {
        let mut lo = [f32::INFINITY; 3];
        let mut hi = [f32::NEG_INFINITY; 3];
        let mut bytes = Vec::with_capacity(positions.len() * 12);
        for p in positions {
            for k in 0..3 {
                lo[k] = lo[k].min(p[k]);
                hi[k] = hi[k].max(p[k]);
                bytes.extend_from_slice(&p[k].to_le_bytes());
            }
        }
        let view = self.view(&bytes, 34962);
        self.accessors.push(json!({
            "bufferView": view, "componentType": 5126, "count": positions.len(), "type": "VEC3", "min": lo, "max": hi,
        }));
        self.accessors.len() - 1
    }

    /// Triangle indices, as shorts when the vertices allow. Returns the accessor.
    pub fn indices(&mut self, indices: &[u32], vertices: usize) -> usize {
        let short = vertices <= usize::from(u16::MAX);
        let mut bytes = Vec::with_capacity(indices.len() * if short { 2 } else { 4 });
        for &i in indices {
            if short {
                bytes.extend_from_slice(&u16::try_from(i).unwrap_or(0).to_le_bytes());
            } else {
                bytes.extend_from_slice(&i.to_le_bytes());
            }
        }
        let view = self.view(&bytes, 34963);
        self.accessors.push(json!({
            "bufferView": view, "componentType": if short { 5123 } else { 5125 }, "count": indices.len(), "type": "SCALAR",
        }));
        self.accessors.len() - 1
    }
}

/// A node's own transform as a column-major 4x4 matrix (its `matrix`, or translation, rotation and scale).
#[must_use]
pub fn local(node: &Value) -> [f64; 16] {
    let num = |v: &Value| v.as_f64().unwrap_or(0.0);
    if let Some(m) = node
        .get("matrix")
        .and_then(Value::as_array)
        .filter(|m| m.len() == 16)
    {
        let mut out = [0.0; 16];
        for (o, v) in out.iter_mut().zip(m) {
            *o = num(v);
        }
        return out;
    }
    let get = |key: &str, default: &[f64]| -> Vec<f64> {
        node.get(key)
            .and_then(Value::as_array)
            .map_or_else(|| default.to_vec(), |a| a.iter().map(num).collect())
    };
    let t = get("translation", &[0.0, 0.0, 0.0]);
    let q = get("rotation", &[0.0, 0.0, 0.0, 1.0]);
    let s = get("scale", &[1.0, 1.0, 1.0]);
    let (x, y, z, w) = (q[0], q[1], q[2], q[3]);
    let r = [
        1.0 - 2.0 * (y * y + z * z),
        2.0 * (x * y + z * w),
        2.0 * (x * z - y * w),
        2.0 * (x * y - z * w),
        1.0 - 2.0 * (x * x + z * z),
        2.0 * (y * z + x * w),
        2.0 * (x * z + y * w),
        2.0 * (y * z - x * w),
        1.0 - 2.0 * (x * x + y * y),
    ];
    [
        r[0] * s[0],
        r[1] * s[0],
        r[2] * s[0],
        0.0,
        r[3] * s[1],
        r[4] * s[1],
        r[5] * s[1],
        0.0,
        r[6] * s[2],
        r[7] * s[2],
        r[8] * s[2],
        0.0,
        t[0],
        t[1],
        t[2],
        1.0,
    ]
}

/// `a * b`, column-major.
#[must_use]
pub fn mul(a: &[f64; 16], b: &[f64; 16]) -> [f64; 16] {
    let mut out = [0.0; 16];
    for c in 0..4 {
        for r in 0..4 {
            out[c * 4 + r] = (0..4).map(|k| a[k * 4 + r] * b[c * 4 + k]).sum();
        }
    }
    out
}

/// A point through a column-major 4x4 matrix.
#[must_use]
pub fn apply(m: &[f64; 16], p: [f32; 3]) -> [f64; 3] {
    let (x, y, z) = (f64::from(p[0]), f64::from(p[1]), f64::from(p[2]));
    [
        m[0] * x + m[4] * y + m[8] * z + m[12],
        m[1] * x + m[5] * y + m[9] * z + m[13],
        m[2] * x + m[6] * y + m[10] * z + m[14],
    ]
}

/// The identity matrix.
pub const IDENTITY: [f64; 16] = [
    1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0,
];
