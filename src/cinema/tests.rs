use super::decode::{Output, decode};
use super::*;
use std::sync::atomic::AtomicBool;

fn atom(kind: &[u8; 4], bytes: Vec<u8>) -> Vec<u8> {
    [&((bytes.len() + 8) as u32).to_be_bytes()[..], kind, &bytes].concat()
}
fn words(v: &[u32]) -> Vec<u8> {
    v.iter().flat_map(|x| x.to_be_bytes()).collect()
}
fn test_movie() -> Vec<u8> {
    const N: u32 = 6;
    let mut enc = crangram_voip::tgcalls::BaselineH264Encoder::new();
    let mut samples = Vec::new();
    let mut sizes = words(&[0, 0, N]);
    let (mut sps, mut pps) = (vec![], vec![]);
    for j in 0..N {
        let data = enc.encode_rgba(&[30 + j as u8 * 30; 64 * 48 * 4], 64, 48);
        let offsets: Vec<_> = data
            .windows(3)
            .enumerate()
            .filter_map(|(i, w)| (w == [0, 0, 1]).then_some(i))
            .chain([data.len()])
            .collect();
        let start = samples.len();
        for pair in offsets.windows(2) {
            let mut nal = &data[pair[0] + 3..pair[1]];
            while let Some(trim) = nal.strip_suffix(&[0]) {
                nal = trim;
            }
            match nal[0] & 31 {
                7 => sps = nal.to_vec(),
                8 => pps = nal.to_vec(),
                1 | 5 => {
                    samples.extend((nal.len() as u32).to_be_bytes());
                    samples.extend(nal);
                }
                _ => {}
            }
        }
        assert!(samples.len() > start);
        sizes.extend(((samples.len() - start) as u32).to_be_bytes());
    }
    let mut config = vec![1, sps[1], sps[2], sps[3], 255, 225];
    config.extend((sps.len() as u16).to_be_bytes());
    config.extend(sps);
    config.push(1);
    config.extend((pps.len() as u16).to_be_bytes());
    config.extend(pps);
    let avc1 = atom(b"avc1", [vec![0; 78], atom(b"avcC", config)].concat());
    let stbl = atom(
        b"stbl",
        [
            atom(b"stsd", [words(&[0, 1]), avc1].concat()),
            atom(b"stsz", sizes),
            atom(b"stsc", words(&[0, 1, 1, N, 1])),
            atom(b"stco", words(&[0, 1, 8])),
            atom(b"stts", words(&[0, 1, N, 40])),
            atom(b"stss", words(&[0, 1, 1])),
        ]
        .concat(),
    );
    let mdia = atom(
        b"mdia",
        [
            atom(b"mdhd", words(&[0, 0, 0, 1000, 40 * N])),
            atom(b"hdlr", [words(&[0, 0]), b"vide".to_vec()].concat()),
            atom(b"minf", stbl),
        ]
        .concat(),
    );
    [atom(b"mdat", samples), atom(b"moov", atom(b"trak", mdia))].concat()
}
#[test]
fn roundtrip_and_seek() {
    let bytes: Arc<[u8]> = test_movie().into();
    for seek in [0, 120, 239] {
        let (tx, rx) = mpsc::sync_channel(32);
        decode(
            &bytes,
            seek,
            &tx,
            &AtomicBool::new(false),
            &Context::default(),
        )
        .unwrap();
        assert!(matches!(
            rx.try_recv(),
            Ok(Output::Start {
                duration: 240,
                audio: false,
                track: None
            })
        ));
        let mut pts = vec![];
        let mut colors = vec![];
        let mut ended = false;
        for value in rx.try_iter() {
            match value {
                Output::Frame(time, image) => {
                    assert_eq!(image.size, [256, 192]);
                    pts.push(time);
                    colors.push(image.pixels[0].r());
                }
                Output::End => ended = true,
                _ => panic!("Unexpected extra event"),
            }
        }
        assert!(ended);
        assert!(colors.windows(2).all(|p| p[0] < p[1]));
        assert_eq!(
            pts,
            (0..6)
                .map(|i| i * 40)
                .filter(|&t| t >= seek.min(200))
                .collect::<Vec<_>>()
        );
    }
    for end in 0..bytes.len() {
        assert!(mp4::Index::parse(&bytes[..end]).is_err());
    }
}
#[test]
fn dropping_view_cancels_download() {
    let (v, mut f) = View::new(1, Source::Message(1), false, false);
    assert!(matches!(
        f.closed.try_recv(),
        Err(tokio::sync::oneshot::error::TryRecvError::Empty)
    ));
    drop(v);
    assert!(matches!(
        f.closed.try_recv(),
        Err(tokio::sync::oneshot::error::TryRecvError::Closed)
    ));
}
