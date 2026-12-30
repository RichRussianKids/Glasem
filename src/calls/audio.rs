use anyhow::{Context, Result, bail, ensure};
use cpal::{
    Device, SampleFormat, Stream, StreamConfig,
    traits::{DeviceTrait, StreamTrait},
};
use crangram_voip::tgcalls::TgCallsSession;
use std::{
    collections::VecDeque,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
};

const RATE: u32 = 48_000;
const FRAME: usize = 960;
type Queue = Arc<Mutex<VecDeque<i16>>>;

// Keep the fractional position between WASAPI callbacks, including on 44.1 kHz devices.
#[derive(Default)]
struct Converter {
    phase: u32,
    last: f32,
}
impl Converter {
    fn push(&mut self, value: f32, from: u32, to: u32, mut emit: impl FnMut(f32)) {
        self.phase += to;
        while self.phase >= from {
            self.phase -= from;
            emit(value + (self.last - value) * self.phase as f32 / to as f32);
        }
        self.last = value;
    }
}
pub(super) struct Audio {
    _mic: Stream,
    _speaker: Stream,
    input: Queue,
    output: Queue,
    failed: Arc<AtomicBool>,
    muted: Arc<AtomicBool>,
    convert: Converter,
    out_rate: u32,
}
fn format(dev: &Device, input: bool) -> Result<StreamConfig> {
    let cfg = if input {
        dev.default_input_config()?
    } else {
        dev.default_output_config()?
    };
    ensure!(
        cfg.sample_format() == SampleFormat::F32
            && cfg.channels() > 0
            && (8000..=192000).contains(&cfg.sample_rate().0),
        crate::lang::t(
            "Windows Float32 audio required (8–192 kHz)",
            "Нужен аудиоформат Windows Float32 (8–192 кГц)"
        )
    );
    Ok(cfg.into())
}
impl Audio {
    pub fn open(muted: bool) -> Result<Self> {
        let mic = crate::devices::device(true).context(crate::lang::t(
            "Microphone unavailable",
            "Микрофон недоступен",
        ))?;
        let speaker = crate::devices::device(false).context(crate::lang::t(
            "Speakers unavailable",
            "Динамики недоступны",
        ))?;
        let ic = format(&mic, true)?;
        let oc = format(&speaker, false)?;
        let input = Arc::new(Mutex::new(VecDeque::with_capacity(FRAME * 5)));
        let output = Arc::new(Mutex::new(VecDeque::<i16>::with_capacity(
            oc.sample_rate.0 as usize / 8,
        )));
        let failed = Arc::new(AtomicBool::new(false));
        let muted = Arc::new(AtomicBool::new(muted));
        let (queue, err, off) = (input.clone(), failed.clone(), muted.clone());
        let mut convert = Converter::default();
        let channels = ic.channels as usize;
        let rate = ic.sample_rate.0;
        let capture = mic
            .build_input_stream(
                &ic,
                move |data: &[f32], _| {
                    if off.load(Ordering::Acquire) {
                        convert = Converter::default();
                        return;
                    }
                    if let Ok(mut q) = queue.try_lock() {
                        for frame in data.chunks_exact(channels) {
                            let mono = frame.iter().sum::<f32>() / channels as f32;
                            convert.push(mono, rate, RATE, |v| {
                                if q.len() >= FRAME * 5 {
                                    q.pop_front();
                                }
                                q.push_back((v * 32767.) as i16);
                            });
                        }
                    }
                },
                move |_| err.store(true, Ordering::Release),
                None,
            )
            .context(crate::lang::t(
                "Check Windows microphone access for Glasem",
                "Проверьте доступ Glasem к микрофону в Windows",
            ))?;
        let (queue, err) = (output.clone(), failed.clone());
        let channels = oc.channels as usize;
        let play = speaker.build_output_stream(
            &oc,
            move |data: &mut [f32], _| {
                if let Ok(mut q) = queue.try_lock() {
                    for f in data.chunks_exact_mut(channels) {
                        f.fill(q.pop_front().unwrap_or_default() as f32 / 32768.);
                    }
                } else {
                    data.fill(0.);
                }
            },
            move |_| err.store(true, Ordering::Release),
            None,
        )?;
        play.play()?;
        capture.play()?;
        Ok(Self {
            _mic: capture,
            _speaker: play,
            input,
            output,
            muted,
            failed,
            convert: Converter::default(),
            out_rate: oc.sample_rate.0,
        })
    }
    pub fn mute(&self, off: bool) {
        self.muted.store(off, Ordering::Release);
        self.input.lock().unwrap().clear();
    }
    pub fn pump(&mut self, tg: &mut TgCallsSession, now: u64) -> Result<()> {
        while let Some(samples) = self.take_frame()? {
            tg.push_mic_pcm(&samples, now)?;
        }
        if self.output.lock().unwrap().len() < self.out_rate as usize / 50 {
            let mut out = [0; FRAME];
            tg.pull_speaker_pcm(&mut out, now);
            self.play_frame(out);
        }
        Ok(())
    }
    pub fn take_frame(&mut self) -> Result<Option<[i16; FRAME]>> {
        if self.failed.load(Ordering::Acquire) {
            bail!(crate::lang::t(
                "Audio device disconnected",
                "Устройство звука отключено"
            ))
        }
        let mut samples = [0i16; FRAME];
        let mut queue = self.input.lock().unwrap();
        if queue.len() < FRAME {
            return Ok(None);
        }
        for (dst, s) in samples.iter_mut().zip(queue.drain(..FRAME)) {
            *dst = s;
        }
        Ok(Some(samples))
    }
    pub fn play_frame(&mut self, samples: [i16; FRAME]) {
        let mut queue = self.output.lock().unwrap();
        if queue.len() > self.out_rate as usize / 10 {
            return;
        }
        for s in samples {
            self.convert
                .push(s as f32, RATE, self.out_rate, |v| queue.push_back(v as i16));
        }
    }
}

#[test]
fn wasapi_resampling_has_no_drift() {
    for rate in [16_000, 44_100, 48_000, 96_000] {
        let mut converter = Converter::default();
        let mut count = 0;
        for _ in 0..rate {
            converter.push(0.4, rate, RATE, |_| count += 1);
        }
        assert_eq!(count, RATE);
    }
}
