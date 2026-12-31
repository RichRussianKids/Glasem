use super::mp4;
use anyhow::{Context as _, Result, ensure};
use eframe::egui::{ColorImage, Context};
use rust_h264::{
    decoder::OrderedDecoder,
    nal::{self, NalUnit, NalUnitType},
};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
    mpsc::{self, Receiver, SyncSender},
};
pub(super) enum Output {
    Start {
        duration: u64,
        audio: bool,
        track: Option<Box<super::Track>>,
    },
    Frame(u64, ColorImage),
    End,
    Error,
}
pub(super) struct Stream {
    pub frames: Receiver<Output>,
    cancel: Arc<AtomicBool>,
}
impl Drop for Stream {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Release);
    }
}
impl Stream {
    pub fn start(bytes: Arc<[u8]>, seek: u64, ctx: Context) -> Self {
        let (tx, frames) = mpsc::sync_channel(3);
        let cancel = Arc::new(AtomicBool::new(false));
        let stop = cancel.clone();
        std::thread::spawn(move || {
            if decode(&bytes, seek, &tx, &stop, &ctx).is_err() && !stop.load(Ordering::Acquire) {
                let _ = tx.send(Output::Error);
            }
            ctx.request_repaint();
        });
        Self { frames, cancel }
    }
}
fn check(n: &NalUnit<'_>) -> Result<()> {
    if n.nal_unit_type == NalUnitType::Sps {
        let s = nal::parse_sps_info(n).map_err(|_| anyhow::anyhow!("Invalid SPS"))?;
        ensure!(
            (1..=2048).contains(&s.coded_width)
                && (1..=2048).contains(&s.coded_height)
                && s.coded_width * s.coded_height <= 2_359_296
                && s.bit_depth_luma == 8
                && s.bit_depth_chroma == 8
                && s.chroma_format == 1
                && s.reference_frames <= 16,
            "Unsupported frame format"
        );
    }
    Ok(())
}
pub(super) fn decode(
    bytes: &Arc<[u8]>,
    seek: u64,
    tx: &SyncSender<Output>,
    stop: &AtomicBool,
    ctx: &Context,
) -> Result<()> {
    let index = mp4::Index::parse(bytes)?;
    let avc = nal::parse_avcc_config(index.config).map_err(anyhow::Error::msg)?;
    let mut decoder = OrderedDecoder::<u64>::new();
    for n in avc.sps_nals.iter().chain(&avc.pps_nals) {
        check(n)?;
        decoder
            .decode_nal_with_meta(n, 0)
            .map_err(|_| anyhow::anyhow!("Invalid configuration"))?;
    }
    tx.send(Output::Start {
        duration: index.duration,
        audio: index.audio,
        track: if index.audio && index.audio_safe && !stop.load(Ordering::Acquire) {
            super::soundtrack(bytes.clone(), seek).ok()
        } else {
            None
        },
    })
    .map_err(|_| anyhow::anyhow!("Closed"))?;
    // Decode from the keyframe and retain the frame covering the requested instant.
    let target = index
        .samples
        .iter()
        .map(|s| s.pts)
        .filter(|&t| t <= seek)
        .max()
        .unwrap_or_default();
    let mut delivered = false;
    let mut send = |frame: rust_h264::decoder::Frame, pts: u64| -> Result<()> {
        if pts < target {
            return Ok(());
        }
        ensure!(!stop.load(Ordering::Acquire), "Closed");
        let image =
            crate::calls::video::rgb(&frame, index.rotation).context("Unsupported video frame")?;
        tx.send(Output::Frame(pts, image))
            .map_err(|_| anyhow::anyhow!("Closed"))?;
        delivered = true;
        ctx.request_repaint();
        Ok(())
    };
    for sample in &index.samples[index.seek(seek)..] {
        if stop.load(Ordering::Acquire) {
            return Ok(());
        }
        let bytes = &bytes[sample.bytes.clone()];
        validate_sample(bytes, avc.length_size)?;
        for n in nal::parse_avcc(bytes, avc.length_size) {
            check(&n)?;
            for (frame, pts) in decoder
                .decode_nal_with_meta(&n, sample.pts)
                .map_err(|_| anyhow::anyhow!("Decode failed"))?
            {
                send(frame, pts)?;
            }
        }
    }
    for (frame, pts) in decoder.flush_with_meta() {
        send(frame, pts)?;
    }
    ensure!(delivered, "No frames");
    let _ = tx.send(Output::End);
    Ok(())
}
fn validate_sample(mut b: &[u8], length: usize) -> Result<()> {
    ensure!(matches!(length, 1 | 2 | 4), "Length");
    let mut count = 0;
    while !b.is_empty() {
        count += 1;
        ensure!(count <= 512 && b.len() >= length, "Invalid NAL");
        let len = b[..length]
            .iter()
            .fold(0usize, |n, v| (n << 8) | usize::from(*v));
        ensure!(len != 0 && len <= b.len() - length, "Invalid NAL length");
        b = &b[length + len..];
    }
    Ok(())
}
#[test]
fn validate_sample_sizes() {
    assert!(validate_sample(&[0, 2, 4, 5, 0, 1, 7], 2).is_ok());
    assert!(validate_sample(&[0, 2, 4], 2).is_err());
    assert!(validate_sample(&[0, 0], 2).is_err());
}
