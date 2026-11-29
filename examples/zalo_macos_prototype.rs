//! Offline Rust backend and egui comparison harness for the macOS SwiftUI prototype.

use anyhow::{bail, Context, Result};
use eframe::egui::{self, Id};
use serde::Serialize;
use std::{
    fs,
    io::{self, Read},
    time::{Duration, Instant},
};
use zalo_rust::{
    chat::{ChatMessage, MediaGroupLayout, Thread},
    gui::ZaloGuiApp,
    message_model::MessageKind,
    session::{LoginInfo, Session},
    store::{persist_threads, MessageStore, StoredMessage},
};

// Bumped when the fixture changes, so an existing demo folder seeds the new one.
const DB: &str = "history-v6.sqlite3";
/// Sample photos: (width, height, two gradient colours). The first three form an album.
const PHOTOS: [(u32, u32, [u8; 3], [u8; 3]); 4] = [
    (1200, 900, [255, 188, 43], [181, 0, 51]),
    (900, 1200, [39, 100, 255], [23, 23, 23]),
    (1000, 1000, [16, 185, 129], [250, 250, 250]),
    (1600, 900, [64, 64, 64], [245, 245, 245]),
];
const STICKER: &str = "demo-sticker.png";
const FILE: &str = "Ghi chú cuộc họp.txt";
const LIMIT: usize = 150;
const SCROLL_POINTS: f32 = 2880.0;
const SCROLL_DURATION: f64 = 4.0;
const PROBE_ID: &str = "macos_chat_scroll_probe";

#[derive(Serialize)]
struct ScrollReport {
    offsets: Vec<(f64, f32)>,
    target_points: f32,
}

fn main() -> Result<()> {
    match std::env::args().nth(1).as_deref() {
        Some("seed") => seed(std::env::args().nth(2).as_deref() == Some("--benchmark")),
        Some("snapshot") => {
            // The same shape the live bridge sends, so the demo exercises the same Swift code.
            let threads: Vec<_> = snapshot()?.iter().map(zalo_rust::gui::swift_chat_dto).collect();
            serde_json::to_writer(io::stdout().lock(), &threads)?;
            Ok(())
        }
        Some("send") => send_sample(),
        Some("media") => {
            // `media <message id> <variant>`: the sample image of a fixture message.
            let id = std::env::args().nth(2).context("Missing message id")?;
            let path = if id.ends_with("-sticker") {
                STICKER.to_owned()
            } else {
                let index = id
                    .rsplit_once("-photo-")
                    .and_then(|(_, n)| n.parse::<usize>().ok())
                    .filter(|n| *n < PHOTOS.len())
                    .context("Not a sample photo")?;
                photo_file(index)
            };
            println!("{}", fs::canonicalize(path)?.display());
            Ok(())
        }
        Some("download") => {
            let mut arguments = std::env::args_os().skip(2);
            let name = arguments.next().context("Missing attachment name")?;
            let destination = arguments.next().context("Missing destination")?;
            if name != FILE {
                bail!("Unknown sample attachment");
            }
            fs::copy(FILE, destination)?;
            Ok(())
        }
        Some("live") => zalo_rust::gui::run_swift_bridge(),
        Some("egui") => run_egui(),
        _ => bail!("Expected seed, snapshot, send, media, or egui"),
    }
}

fn seed(benchmark: bool) -> Result<()> {
    let mut store = MessageStore::open(DB)?;
    if !store.all_threads()?.is_empty() {
        return Ok(());
    }
    let base = chrono::Local::now()
        .date_naive()
        .and_hms_opt(9, 0, 0)
        .context("Invalid fixture date")?
        .and_local_timezone(chrono::Local)
        .earliest()
        .context("Invalid fixture timezone")?
        .timestamp_millis();
    let lines = [
        "Chiều nay mình gọi nhé?",
        "Mình sẽ gọi lại sau khi tan làm.",
        "Mình gửi lại bản ghi chú sau khi xem xong nhé.",
        "Cảm ơn bạn! Mình sẽ kiểm tra lịch rồi nhắn lại.",
        "Bạn mở lại đoạn tin nhắn hôm qua và xem giúp mình thời gian đã hẹn nhé.",
        "Được rồi, hẹn gặp lại.",
    ];
    let mut threads = Vec::new();
    for (index, name) in ["Minh Anh", "Hoàng Nam", "Mai Linh"].iter().enumerate() {
        let id = format!("200{index}");
        let count = if benchmark { LIMIT } else { 26 - index * 4 };
        let mut messages = (0..count)
            .map(|i| {
                let outgoing = (i / 2) % 2 == 1;
                let ts = base + i as i64 * 35_000 - index as i64 * 600_000;
                ChatMessage {
                    id: format!("{id}-{i:04}"),
                    sender: if outgoing { "1000".into() } else { id.clone() },
                    text: lines[(i + index) % lines.len()].into(),
                    time: zalo_rust::clock::message_time(ts),
                    ts,
                    is_outgoing: outgoing,
                    ..Default::default()
                }
            })
            .collect::<Vec<_>>();
        if !benchmark && index == 0 {
            // A reaction, a reply and an edit, so the demo shows each.
            let last = messages.len() - 1;
            messages[last - 1].reaction_summaries = vec![zalo_rust::reactions::ReactionSummary {
                emoji: "❤️".into(),
                count: 2,
                ..Default::default()
            }];
            let quoted = messages[last - 2].clone();
            messages[last].reply_to_id = Some(quoted.id);
            messages[last].reply_to_sender = Some(if quoted.is_outgoing { "Bạn".into() } else { (*name).into() });
            messages[last].reply_to_text = Some(quoted.text);
            if let Some(outgoing) = messages.iter_mut().rev().find(|m| m.is_outgoing) {
                outgoing.edited = true;
            }
            messages[last - 4].is_pinned = true;
            let mut ts = base + count as i64 * 35_000;
            for (n, _) in PHOTOS.iter().enumerate() {
                let outgoing = n == 3;
                ts += 20_000;
                messages.push(ChatMessage {
                    kind: MessageKind::Photo,
                    id: format!("{id}-photo-{n}"),
                    sender: if outgoing { "1000".into() } else { id.clone() },
                    text: if outgoing {
                        "Ảnh chụp chiều nay".into()
                    } else {
                        "[Hình ảnh]".into()
                    },
                    link_src: Some("Hình ảnh Zalo".into()),
                    link_thumb: Some(format!("https://photo-demo.zdn.vn/sample/{n}.jpg")),
                    media_group: (n < 3).then(|| MediaGroupLayout::new("demo-album", n as u32, 3)),
                    time: zalo_rust::clock::message_time(ts),
                    ts,
                    is_outgoing: outgoing,
                    ..Default::default()
                });
            }
            ts += 20_000;
            messages.push(ChatMessage {
                kind: MessageKind::Sticker,
                id: format!("{id}-sticker"),
                sender: id.clone(),
                text: "[Nhãn dán]".into(),
                sticker_id: Some(1),
                sticker_cate_id: Some(0),
                time: zalo_rust::clock::message_time(ts),
                ts,
                ..Default::default()
            });
            ts += 20_000;
            // Call records as Zalo logs them: missed video, outgoing voice, incoming video.
            for (n, (text, outgoing)) in [
                ("Bạn bị nhỡ", false),
                ("Cuộc gọi thoại đi (125s)", true),
                ("Cuộc gọi video đến (1520s)", false),
            ]
            .into_iter()
            .enumerate()
            {
                messages.push(ChatMessage {
                    id: format!("call_{id}_{n}"),
                    sender: if outgoing { "1000".into() } else { id.clone() },
                    text: text.into(),
                    link_desc: (n == 0).then(|| "Cuộc gọi video".into()),
                    is_outgoing: outgoing,
                    time: zalo_rust::clock::message_time(ts),
                    ts,
                    ..Default::default()
                });
                ts += 20_000;
            }
            let link = "https://vi.wikipedia.org/wiki/H%E1%BB%99i_An";
            messages.push(ChatMessage {
                kind: MessageKind::Link,
                id: format!("{id}-link"),
                sender: id.clone(),
                text: link.into(),
                link_url: Some(link.into()),
                link_title: Some("Hội An – Wikipedia tiếng Việt".into()),
                link_desc: Some("Đô thị cổ bên sông Thu Bồn, nổi tiếng với phố đèn lồng và những ngôi nhà gỗ.".into()),
                time: zalo_rust::clock::message_time(ts),
                ts,
                ..Default::default()
            });
            ts += 20_000;
            messages.push(ChatMessage {
                kind: MessageKind::File,
                id: format!("{id}-file"),
                sender: id.clone(),
                text: format!("[Tập tin] {FILE}"),
                link_title: Some(FILE.into()),
                // Never fetched: the demo's `download` copies the local sample instead.
                link_url: Some("https://files-demo.zdn.vn/sample/ghi-chu-cuoc-hop.txt".into()),
                time: zalo_rust::clock::message_time(ts),
                ts,
                ..Default::default()
            });
        }
        threads.push(Thread {
            id,
            name: (*name).into(),
            messages,
            ..Default::default()
        });
    }
    if !benchmark {
        for (n, &(width, height, from, to)) in PHOTOS.iter().enumerate() {
            write_sample_photo(&photo_file(n), width, height, from, to)?;
        }
        write_sample_sticker(STICKER)?;
        fs::write(
            FILE,
            "Ghi chú cuộc họp\n\n- Xem lại lịch chiều nay.\n- Chia sẻ bản cuối trước thứ Sáu.\n",
        )?;
    }
    persist_threads(&mut store, &threads)?;
    Ok(())
}

fn photo_file(index: usize) -> String {
    format!("demo-photo-{index}.png")
}

/// A diagonal gradient with soft circles, so photos are easy to tell apart.
fn write_sample_photo(path: &str, width: u32, height: u32, from: [u8; 3], to: [u8; 3]) -> Result<()> {
    let image = image::RgbImage::from_fn(width, height, |x, y| {
        let t = (x as f32 / width as f32 + y as f32 / height as f32) / 2.0;
        let (cx, cy) = (width as f32 * 0.68, height as f32 * 0.38);
        let distance = ((x as f32 - cx).powi(2) + (y as f32 - cy).powi(2)).sqrt();
        let glow = (1.0 - distance / (width.min(height) as f32 * 0.35)).clamp(0.0, 1.0) * 0.35;
        image::Rgb(std::array::from_fn(|c| {
            let base = from[c] as f32 + (to[c] as f32 - from[c] as f32) * t;
            (base + (255.0 - base) * glow) as u8
        }))
    });
    image.save(path)?;
    Ok(())
}

/// A round yellow face on transparency, standing in for a fetched sticker.
fn write_sample_sticker(path: &str) -> Result<()> {
    let size = 260u32;
    let image = image::RgbaImage::from_fn(size, size, |x, y| {
        let (dx, dy) = (x as f32 - 130.0, y as f32 - 130.0);
        let r = (dx * dx + dy * dy).sqrt();
        let eye = |ex: f32| ((x as f32 - ex).powi(2) + (y as f32 - 105.0).powi(2)).sqrt() < 14.0;
        let smile = (r - 70.0).abs() < 7.0 && dy > 25.0;
        if r > 118.0 {
            image::Rgba([0, 0, 0, 0])
        } else if eye(95.0) || eye(165.0) || smile {
            image::Rgba([60, 42, 2, 255])
        } else {
            image::Rgba([255, 188, 43, 255])
        }
    });
    image.save(path)?;
    Ok(())
}

fn snapshot() -> Result<Vec<Thread>> {
    let store = MessageStore::open(DB)?;
    let mut threads = Vec::new();
    store.hydrate_threads(&mut threads, LIMIT)?;
    threads
        .sort_by_key(|thread| std::cmp::Reverse(thread.messages.last().map(|message| message.ts)));
    Ok(threads)
}

fn send_sample() -> Result<()> {
    let mut input = String::new();
    // A draft is bounded before deserialization and never appears in process arguments.
    io::stdin().take(65_537).read_to_string(&mut input)?;
    let (thread_id, id, text): (String, String, String) = serde_json::from_str(&input)?;
    let text = text.trim();
    let mut store = MessageStore::open(DB)?;
    if input.len() > 65_536
        || text.is_empty()
        || !store
            .all_threads()?
            .iter()
            .any(|t| t.thread_id == thread_id)
    {
        bail!("Invalid sample message");
    }
    let ts = chrono::Local::now().timestamp_millis();
    let message = ChatMessage {
        id,
        sender: "1000".into(),
        text: text.to_owned(),
        ts,
        time: zalo_rust::clock::message_time(ts),
        is_outgoing: true,
        ..Default::default()
    };
    let mut row = StoredMessage::from(&message);
    row.thread_id = thread_id;
    store.upsert_message(&row)?;
    Ok(())
}

struct EguiBenchmark {
    app: ZaloGuiApp,
    start: Instant,
    position: f32,
    ready: bool,
    anchor: Option<f32>,
    report: ScrollReport,
}

impl eframe::App for EguiBenchmark {
    fn update(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
        let elapsed = self.start.elapsed().as_secs_f64();
        if elapsed >= 2.0 && !self.ready {
            fs::write("benchmark.ready", b"ready").expect("write benchmark marker");
            self.ready = true;
        }
        let time = (elapsed - 5.0).clamp(0.0, SCROLL_DURATION);
        let step = (time * 60.0).floor() as f32;
        let target = SCROLL_POINTS * step / (SCROLL_DURATION as f32 * 60.0);
        let delta = target - self.position;
        self.position = target;
        if delta > 0.0 {
            ctx.input_mut(|input| input.smooth_scroll_delta.y = delta);
        }
        self.app.update(ctx, frame);
        if let Some(offset) = ctx.data(|d| d.get_temp::<f32>(Id::new(PROBE_ID))) {
            if elapsed < 5.0 {
                self.anchor = Some(offset);
            } else if elapsed <= 9.3 {
                if let Some(anchor) = self.anchor {
                    let distance = anchor - offset;
                    if distance.abs() > 0.1
                        && self
                            .report
                            .offsets
                            .last()
                            .is_none_or(|(_, prior)| (distance - prior).abs() > 0.1)
                    {
                        self.report
                            .offsets
                            .push((self.start.elapsed().as_secs_f64() - 5.0, distance));
                    }
                }
            }
        }
        if elapsed >= 10.0 {
            fs::write(
                "scroll.json",
                serde_json::to_vec(&self.report).expect("encode benchmark"),
            )
            .expect("write benchmark");
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }

    fn raw_input_hook(&mut self, _ctx: &egui::Context, input: &mut egui::RawInput) {
        input
            .events
            .push(egui::Event::PointerMoved(egui::pos2(850.0, 360.0)));
    }
}

fn run_egui() -> Result<()> {
    let threads = snapshot()?;
    let mut session = Session::new(false, false, false)?;
    session.set_proxy(Some("http://127.0.0.1:1"))?;
    session.login = Some(LoginInfo {
        uin: "1000".into(),
        display_name: "Lan Nguyễn".into(),
        zpw_sek: "synthetic-local-benchmark".into(),
        zpw_enk: "AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA=".into(),
        ..Default::default()
    });
    fs::write(
        "app_settings.json",
        r#"{"theme_mode":"light","enable_notifications":false}"#,
    )?;
    eframe::run_native(
        "Zalo · egui",
        eframe::NativeOptions {
            viewport: egui::ViewportBuilder::default().with_inner_size([1020.0, 720.0]),
            ..Default::default()
        },
        Box::new(|cc| {
            let app = ZaloGuiApp::new(cc, session, false, threads);
            cc.egui_ctx
                .data_mut(|data| data.insert_temp(Id::new(PROBE_ID), 0.0_f32));
            let ctx = cc.egui_ctx.clone();
            std::thread::spawn(move || {
                let start = Instant::now();
                for frame in 0..=615 {
                    if let Some(delay) = (start + Duration::from_secs_f64(f64::from(frame) / 60.0))
                        .checked_duration_since(Instant::now())
                    {
                        std::thread::sleep(delay);
                    }
                    ctx.request_repaint();
                }
            });
            Ok(Box::new(EguiBenchmark {
                app,
                start: Instant::now(),
                position: 0.0,
                ready: false,
                anchor: None,
                report: ScrollReport {
                    offsets: Vec::new(),
                    target_points: SCROLL_POINTS,
                },
            }))
        }),
    )
    .map_err(|error| anyhow::anyhow!("Cannot open comparison window: {error}"))
}
