use super::*;
use grammers_client::{Client, media::Document};
use rasterlottie::{Animation, RenderConfig, Renderer};
use std::io::Read;
use std::sync::mpsc::{Receiver, SyncSender, sync_channel};

pub struct Clip {
    frames: Vec<ColorImage>,
    interval: Duration,
}
#[derive(Default)]
pub struct Player {
    id: Option<i64>,
    rx: Option<Receiver<Clip>>,
    clip: Option<Clip>,
    start: Option<Instant>,
    texture: Option<TextureHandle>,
    index: usize,
}
impl Player {
    pub fn frame(
        &mut self,
        doc: Option<&(i64, Document)>,
        link: &network::Link,
        ctx: &Context,
    ) -> Option<&TextureHandle> {
        let (id, document) = doc?;
        if self.id != Some(*id) {
            let (tx, rx) = sync_channel(1);
            *self = Self {
                id: Some(*id),
                rx: Some(rx),
                ..Default::default()
            };
            let _ = link
                .tx
                .send(Request::GiftMotion(Box::new(document.clone()), tx));
        }
        if let Some(rx) = &self.rx
            && let Ok(frames) = rx.try_recv()
        {
            self.clip = Some(frames);
            self.start = Some(Instant::now());
            self.rx = None;
        }
        let clip = self.clip.as_ref()?;
        let i = (self.start?.elapsed().as_nanos() / clip.interval.as_nanos()) as usize
            % clip.frames.len();
        if let Some(t) = &mut self.texture {
            if self.index != i {
                t.set(clip.frames[i].clone(), TextureOptions::LINEAR);
            }
        } else {
            self.texture = Some(ctx.load_texture(
                "gift-motion",
                clip.frames[i].clone(),
                TextureOptions::LINEAR,
            ));
        }
        self.index = i;
        ctx.request_repaint_after(clip.interval);
        self.texture.as_ref()
    }
}
pub async fn play(client: Client, doc: Document, tx: SyncSender<Clip>, ctx: Context) {
    let mut stream = client.iter_download(&doc);
    let mut bytes = Vec::new();
    while let Ok(Some(chunk)) = stream.next().await {
        if bytes.len() + chunk.len() > 256 * 1024 {
            return;
        }
        bytes.extend(chunk);
    }
    if Some(bytes.len()) != doc.size() {
        return;
    }
    static LIMIT: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(2);
    let Ok(permit) = LIMIT.try_acquire() else {
        return;
    };
    let _ = tokio::task::spawn_blocking(move || {
        let _permit = permit;
        if let Some(clip) = decode(&bytes) {
            let _ = tx.send(clip);
            ctx.request_repaint();
        }
    })
    .await;
}
fn decode(data: &[u8]) -> Option<Clip> {
    let mut s = String::new();
    flate2::read::GzDecoder::new(data)
        .take(2_097_153)
        .read_to_string(&mut s)
        .ok()?;
    if s.len() > 2_097_152 {
        return None;
    }
    let a = Animation::from_json_str(&s).ok()?;
    if !(1..=1024).contains(&a.width)
        || !(1..=1024).contains(&a.height)
        || a.layers.len() > 250
        || !(1.0..=120.).contains(&a.frame_rate)
    {
        return None;
    }
    let duration = (a.out_point - a.in_point) / a.frame_rate;
    if !(0.02..=6.).contains(&duration) {
        return None;
    }
    let count = (duration * 24.).ceil().clamp(1., 72.) as usize;
    let mut config = RenderConfig::default();
    config.scale = 240. / a.width.max(a.height) as f32;
    let renderer = Renderer::default();
    let prepared = renderer.prepare(&a).ok()?;
    let start = Instant::now();
    let mut frames = Vec::new();
    for i in 0..count {
        let at = a.in_point + (a.out_point - a.in_point) * i as f32 / count as f32;
        let f = prepared.render_frame(at, config).ok()?;
        if start.elapsed() > Duration::from_secs(5) {
            return None;
        }
        frames.push(ColorImage::from_rgba_unmultiplied(
            [f.width as usize, f.height as usize],
            &f.pixels,
        ));
    }
    if !frames.iter().any(|f| f.pixels.iter().any(|p| p.a() > 0)) {
        return None;
    }
    Some(Clip {
        frames,
        interval: Duration::from_secs_f32(duration / count as f32),
    })
}
#[test]
fn rejects_broken_animation() {
    assert!(decode(b"bad tgs").is_none());
}
#[test]
fn renders_compressed_animation() {
    use std::io::Write;
    let mut input = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
    input.write_all(br#"{
"v":"5.7.6","fr":24,"ip":0,"op":3,"w":128,"h":128,
"layers":[{"ty":4,"ind":1,"shapes":[{"ty":"gr","it":[
{"ty":"rc","p":{"a":1,"k":[{"t":0,"s":[32,64],"e":[96,64]},{"t":2,"s":[96,64]}]},"s":{"a":0,"k":[30,30]},"r":{"a":0,"k":6}},
{"ty":"fl","c":{"a":0,"k":[1,0.7,0,1]},"o":{"a":0,"k":100}},
{"ty":"tr","a":{"a":0,"k":[0,0]},"p":{"a":0,"k":[0,0]},"s":{"a":0,"k":[100,100]},"r":{"a":0,"k":0},"o":{"a":0,"k":100}}
]}]}]}"#).unwrap();
    let clip = decode(&input.finish().unwrap()).expect("visible gift");
    assert_eq!(clip.frames.len(), 3);
    assert_eq!(clip.frames[0].size, [240, 240]);
    assert!(clip.frames[0].pixels != clip.frames[2].pixels);
}
