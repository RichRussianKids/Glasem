//! A bounded index for nonfragmented MP4. Only the selected AVC track is
//! indexed. Keep the original media bytes once and borrow each sample.
use anyhow::{Context, Result, ensure};
use std::ops::Range;
const MAX_FRAMES: usize = 90_000;
pub(super) struct Sample {
    pub bytes: Range<usize>,
    pub pts: u64,
    pub key: bool,
}
pub(super) struct Index<'a> {
    pub samples: Vec<Sample>,
    pub config: &'a [u8],
    pub duration: u64,
    pub rotation: i32,
    pub audio: bool,
    pub audio_safe: bool,
}
fn block(s: &[u8], offset: usize, n: usize) -> Result<&[u8]> {
    s.get(offset..offset.checked_add(n).context("offset")?)
        .context("Truncated MP4")
}
fn u32_at(s: &[u8], n: usize) -> Result<u32> {
    Ok(u32::from_be_bytes(block(s, n, 4)?.try_into()?))
}
fn u64_at(s: &[u8], n: usize) -> Result<u64> {
    Ok(u64::from_be_bytes(block(s, n, 8)?.try_into()?))
}
type Atom<'a> = ([u8; 4], &'a [u8]);
fn boxes(mut s: &[u8]) -> Result<Vec<Atom<'_>>> {
    let mut out = vec![];
    while !s.is_empty() {
        ensure!(out.len() < 4096, "MP4 atom limit");
        let (n, header) = match u32_at(s, 0)? {
            0 => (s.len(), 8),
            1 => (usize::try_from(u64_at(s, 8)?)?, 16),
            n => (n as usize, 8),
        };
        ensure!(header <= n && n <= s.len(), "Invalid MP4 atom");
        out.push((block(s, 4, 4)?.try_into()?, &s[header..n]));
        s = &s[n..];
    }
    Ok(out)
}
fn get<'a>(list: &[Atom<'a>], key: &[u8; 4]) -> Option<&'a [u8]> {
    list.iter().find(|p| &p.0 == key).map(|p| p.1)
}
fn require<'a>(list: &[Atom<'a>], key: &[u8; 4]) -> Result<&'a [u8]> {
    get(list, key).context("Missing MP4 atom")
}
fn table(s: &[u8], stride: usize) -> Result<std::slice::ChunksExact<'_, u8>> {
    let count = u32_at(s, 4)? as usize;
    ensure!(count <= MAX_FRAMES, "MP4 table limit");
    Ok(block(s, 8, count * stride)?.chunks_exact(stride))
}
fn times(data: &[u8], count: usize, signed: bool) -> Result<Vec<i64>> {
    let mut result = Vec::with_capacity(count);
    for row in table(data, 8)? {
        let n = u32_at(row, 0)? as usize;
        ensure!(n > 0 && n <= count - result.len(), "Invalid timing table");
        let v = u32_at(row, 4)?;
        result.resize(
            result.len() + n,
            if signed { v as i32 as i64 } else { v as i64 },
        );
    }
    ensure!(result.len() == count, "Incomplete timing table");
    Ok(result)
}
// The audio demuxer reads every track. Check declared sizes and counts
// before handing the file over, even for tracks we don't play.
fn validate_track(mdia: &[Atom<'_>]) -> Result<()> {
    let minf = boxes(require(mdia, b"minf")?)?;
    let stbl = boxes(require(&minf, b"stbl")?)?;
    for (name, data) in stbl {
        let stride = match &name {
            b"stsz" => {
                let n = u32_at(data, 8)? as usize;
                ensure!(n <= 240_000, "Sample limit");
                let size = u32_at(data, 4)?;
                if size == 0 {
                    for row in block(data, 12, n * 4)?.as_chunks::<4>().0 {
                        ensure!(u32_at(row, 0)? <= 8 * 1024 * 1024, "Invalid sample");
                    }
                } else {
                    ensure!(size <= 8 * 1024 * 1024, "Invalid sample");
                }
                continue;
            }
            b"stco" | b"stss" => 4,
            b"co64" | b"stts" | b"ctts" => 8,
            b"stsc" => 12,
            b"stsd" => {
                ensure!(u32_at(data, 4)? == 1, "Multiple descriptions");
                continue;
            }
            b"stz2" => anyhow::bail!("Compact sample table"),
            _ => continue,
        };
        let count = u32_at(data, 4)? as usize;
        ensure!(count <= 240_000, "Table limit");
        block(data, 8, count * stride)?;
    }
    Ok(())
}
fn rotation(tkhd: &[u8]) -> i32 {
    let base: usize = if tkhd.first() == Some(&1) { 52 } else { 40 };
    let val = |p: usize| u32_at(tkhd, base + p).unwrap_or_default() as i32;
    match (val(0), val(4), val(12), val(16)) {
        (0, 65536, -65536, 0) => 90,
        (-65536, 0, 0, -65536) => 180,
        (0, -65536, 65536, 0) => 270,
        _ => 0,
    }
}
impl<'a> Index<'a> {
    pub fn parse(bytes: &'a [u8]) -> Result<Self> {
        let top = boxes(bytes)?;
        ensure!(get(&top, b"moof").is_none(), "Fragmented MP4");
        let moov = boxes(require(&top, b"moov")?)?;
        let mut video = None;
        let mut audio_safe = moov.iter().filter(|(k, _)| k == b"trak").count() <= 8
            && top.iter().filter(|(k, _)| k == b"moov").count() == 1;
        let mdat: Vec<_> = top
            .iter()
            .filter(|(k, _)| k == b"mdat")
            .map(|(_, chunk)| {
                let start = chunk.as_ptr() as usize - bytes.as_ptr() as usize;
                start..start + chunk.len()
            })
            .collect();
        ensure!(!mdat.is_empty(), "Missing media data");
        let mut audio = false;
        for (_, trak) in moov.iter().filter(|(k, _)| k == b"trak") {
            let track = boxes(trak)?;
            let mdia = boxes(require(&track, b"mdia")?)?;
            audio_safe = audio_safe && validate_track(&mdia).is_ok();
            let kind = block(require(&mdia, b"hdlr")?, 8, 4)?;
            if kind == b"soun" {
                audio = true;
            }
            if kind == b"vide" && video.is_none() {
                let mdhd = require(&mdia, b"mdhd")?;
                let scale = u32_at(mdhd, if mdhd.first() == Some(&1) { 20 } else { 12 })? as i64;
                ensure!(scale > 0, "Invalid timescale");
                let minf = boxes(require(&mdia, b"minf")?)?;
                let stbl = boxes(require(&minf, b"stbl")?)?;
                let stsd = require(&stbl, b"stsd")?;
                let entries = boxes(stsd.get(8..).context("stsd")?)?;
                let Some((b"avc1" | b"avc3", sample)) = entries.first().map(|(k, s)| (k, *s))
                else {
                    continue;
                };
                let config = require(&boxes(sample.get(78..).context("avc1")?)?, b"avcC")?;
                ensure!(config.len() < 65536, "Invalid AVC config");
                let rot = get(&track, b"tkhd").map(rotation).unwrap_or(0);
                video = Some((scale, stbl, config, rot));
            }
        }
        let (scale, stbl, config, rotation) = video.context("Only H.264 MP4 video is supported")?;
        let sizes = require(&stbl, b"stsz")?;
        let fixed = u32_at(sizes, 4)? as usize;
        let count = u32_at(sizes, 8)? as usize;
        ensure!((1..=MAX_FRAMES).contains(&count), "MP4 frame limit");
        let durations = times(require(&stbl, b"stts")?, count, false)?;
        let offsets = if let Some(ctts) = get(&stbl, b"ctts") {
            times(ctts, count, ctts.first() == Some(&1))?
        } else {
            vec![0; count]
        };
        let mut keys = vec![false; count];
        if let Some(sync) = get(&stbl, b"stss") {
            for s in table(sync, 4)? {
                let n = u32_at(s, 0)? as usize;
                ensure!((1..=count).contains(&n), "Invalid sync sample");
                keys[n - 1] = true;
            }
        }
        keys[0] = true;
        let chunks = table(require(&stbl, b"stsc")?, 12)?
            .map(|row| {
                ensure!(u32_at(row, 8)? == 1, "Multiple descriptions");
                Ok((u32_at(row, 0)? as usize, u32_at(row, 4)? as usize))
            })
            .collect::<Result<Vec<_>>>()?;
        ensure!(
            chunks.first().is_some_and(|p| p.0 == 1) && chunks.windows(2).all(|p| p[0].0 < p[1].0),
            "Invalid chunks"
        );
        let (entries, stride) = if let Some(x) = get(&stbl, b"stco") {
            (x, 4)
        } else {
            (require(&stbl, b"co64")?, 8)
        };
        let mut samples = Vec::with_capacity(count);
        let mut run = 0;
        let mut dts = 0i64;
        let mut last_end = 0;
        let mut data_chunks = mdat.into_iter().peekable();
        let mut display_end = 0i64;
        let first = offsets[0];
        for (i, row) in table(entries, stride)?.enumerate() {
            if run + 1 < chunks.len() && chunks[run + 1].0 <= i + 1 {
                run += 1;
            }
            let mut pos = if stride == 8 {
                usize::try_from(u64_at(row, 0)?)?
            } else {
                u32_at(row, 0)? as usize
            };
            ensure!(
                pos >= last_end && chunks[run].1 > 0 && chunks[run].1 <= count - samples.len(),
                "Invalid chunk offset"
            );
            for _ in 0..chunks[run].1 {
                let n = samples.len();
                let size = if fixed == 0 {
                    u32_at(sizes, 12 + 4 * n)? as usize
                } else {
                    fixed
                };
                ensure!(
                    size > 0 && size <= 8 * 1024 * 1024 && size <= bytes.len().saturating_sub(pos),
                    "Invalid frame size"
                );
                let pts = (dts + offsets[n] - first).max(0) * 1000 / scale;
                ensure!(pts <= 3_600_000, "Invalid timestamp");
                while data_chunks.peek().is_some_and(|r| r.end <= pos) {
                    data_chunks.next();
                }
                ensure!(
                    data_chunks
                        .peek()
                        .is_some_and(|r| r.start <= pos && pos + size <= r.end),
                    "Sample outside mdat"
                );
                display_end = display_end.max(pts + (durations[n] * 1000 / scale).max(1));
                samples.push(Sample {
                    bytes: pos..pos + size,
                    pts: pts as u64,
                    key: keys[n],
                });
                pos += size;
                dts += durations[n];
            }
            last_end = pos;
        }
        ensure!(samples.len() == count, "Incomplete MP4");
        let duration = (dts * 1000 / scale).max(display_end);
        ensure!((1..=3_600_000).contains(&duration), "Invalid duration");
        Ok(Self {
            samples,
            config,
            duration: duration as u64,
            rotation,
            audio,
            audio_safe,
        })
    }
    pub fn seek(&self, ms: u64) -> usize {
        self.samples
            .iter()
            .rposition(|s| s.key && s.pts <= ms)
            .unwrap_or_default()
    }
}
#[test]
fn rejects_broken_tables() {
    assert!(boxes(&[0, 0, 0, 1, 1, 2, 3, 4]).is_err());
    assert!(boxes(&[0, 0, 0, 4, 0, 0, 0, 0]).is_err());
    assert!(
        times(
            &[0, 0, 0, 0, 0, 0, 0, 1, 255, 255, 255, 255, 0, 0, 0, 1],
            1,
            false
        )
        .is_err()
    );
    assert!(Index::parse(&[]).is_err());
}
