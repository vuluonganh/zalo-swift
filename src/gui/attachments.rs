//! Composer attachment queue: native multi-file / folder pickers, clipboard file lists and
//! thumbnail preparation for the pending-attachment strip above the composer.

use std::path::{Path, PathBuf};

use eframe::egui;

/// Upper bound on queued attachments, matching the official Zalo PC composer limit.
pub const MAX_PENDING_ATTACHMENTS: usize = 50;

/// Longest edge (px) of the decoded preview kept for each queued image.
const THUMB_EDGE: u32 = 128;

/// Which native dialog the attach controls open.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PickMode {
    /// Multi-select dialog filtered to image types.
    Images,
    /// Multi-select dialog for any file type.
    Files,
    /// Folder dialog; every visible top-level file inside it is queued.
    Folder,
}

/// A file ready to be queued, with an optional decoded preview produced off the UI thread.
pub struct PreparedAttachment {
    pub path: PathBuf,
    /// `(width, height, thumbnail)` when the file decodes as an image.
    pub preview: Option<(u32, u32, egui::ColorImage)>,
}

/// A file waiting in the composer strip until the user presses Enter.
pub struct PendingAttachment {
    pub path: PathBuf,
    /// Original pixel size for images.
    pub dims: Option<(u32, u32)>,
    pub thumb: Option<egui::TextureHandle>,
}

/// Result of resolving a pick or paste into queueable files.
pub struct PreparedBatch {
    pub items: Vec<PreparedAttachment>,
    /// Files dropped because the batch exceeded [`MAX_PENDING_ATTACHMENTS`].
    pub truncated: usize,
}

/// Lowercase extensions sent as photos rather than generic files.
pub fn is_image_path(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_ascii_lowercase())
        .is_some_and(|e| matches!(e.as_str(), "png" | "jpg" | "jpeg" | "webp" | "gif" | "bmp"))
}

pub fn is_video_path(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_ascii_lowercase())
        .is_some_and(|e| matches!(e.as_str(), "mp4" | "mov" | "mkv" | "webm" | "avi" | "m4v"))
}

/// Whether pasted text is what a file manager puts on the clipboard next to copied files:
/// one photo or video name (or path) per line. Finder copies only the names, so the files
/// themselves still have to be read from the pasteboard.
pub fn looks_like_copied_file_names(text: &str) -> bool {
    let lines: Vec<&str> = text
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .collect();
    !lines.is_empty()
        && lines.len() <= MAX_PENDING_ATTACHMENTS
        && lines.iter().all(|line| {
            let path = Path::new(line);
            line.len() <= 255
                && !line.contains("://")
                && (is_image_path(path) || is_video_path(path))
        })
}

/// Still-photo types Zalo groups into an album; GIFs are sent standalone like Zalo Web.
fn is_album_photo(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_ascii_lowercase())
        .is_some_and(|e| matches!(e.as_str(), "png" | "jpg" | "jpeg" | "webp" | "bmp"))
}

/// For each path, its `(index, total)` slot in the album, or `None` when it is sent
/// standalone. An album forms only when at least two still photos are queued.
pub fn plan_album_slots(paths: &[PathBuf]) -> Vec<Option<(u32, u32)>> {
    let total = paths.iter().filter(|p| is_album_photo(p)).count();
    if total < 2 {
        return vec![None; paths.len()];
    }
    let total = total as u32;
    let mut next = 0u32;
    paths
        .iter()
        .map(|p| {
            is_album_photo(p).then(|| {
                let slot = next;
                next += 1;
                (slot, total)
            })
        })
        .collect()
}

/// Reorder a queue so its album photos are sent back to back, starting where the first one
/// was queued; everything else keeps its relative order. Album members must be consecutive
/// in the conversation to render as one grid, so a document or GIF queued between two photos
/// is sent right after the album instead of splitting it.
pub fn album_send_order(paths: Vec<PathBuf>) -> Vec<PathBuf> {
    if paths.iter().filter(|p| is_album_photo(p)).count() < 2 {
        return paths;
    }
    let Some(first) = paths.iter().position(|p| is_album_photo(p)) else {
        return paths;
    };
    let (photos, others): (Vec<PathBuf>, Vec<PathBuf>) =
        paths.into_iter().partition(|p| is_album_photo(p));
    let mut others = others.into_iter();
    let mut out: Vec<PathBuf> = others.by_ref().take(first).collect();
    out.extend(photos);
    out.extend(others);
    out
}

/// Split a Win32 `GetOpenFileNameW` multi-select buffer into absolute paths.
///
/// With `OFN_ALLOWMULTISELECT | OFN_EXPLORER` the buffer is either one full path
/// (`C:\a\b.png\0\0`) or the directory followed by bare names (`C:\a\0b.png\0c.png\0\0`).
// Only the Win32 dialog produces this format; tests exercise it on every platform.
/// Split newline-separated dialog output (zenity, kdialog, osascript) into paths.
pub fn parse_line_paths(stdout: &str) -> Vec<PathBuf> {
    stdout
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .map(PathBuf::from)
        .collect()
}

/// List the visible, non-empty regular files directly inside `dir`, sorted by name
/// (case-insensitive). Subfolders are not descended into.
///
/// # Errors
/// Returns an error when `dir` cannot be read.
pub fn list_folder_files(dir: &Path) -> std::io::Result<Vec<PathBuf>> {
    let mut files: Vec<PathBuf> = Vec::new();
    for entry in std::fs::read_dir(dir)? {
        let Ok(entry) = entry else { continue };
        let path = entry.path();
        let hidden_name = entry.file_name().to_string_lossy().starts_with('.');
        if hidden_name {
            continue;
        }
        // `fs::metadata` follows symlinks so linked files are included like Explorer does.
        let Ok(meta) = std::fs::metadata(&path) else {
            continue;
        };
        if !meta.is_file() || meta.len() == 0 || is_os_hidden(&meta) {
            continue;
        }
        files.push(path);
    }
    files.sort_by_key(|p| {
        p.file_name()
            .map(|n| n.to_string_lossy().to_lowercase())
            .unwrap_or_default()
    });
    Ok(files)
}


/// Unix has no hidden attribute; dot-files are filtered by name instead.
fn is_os_hidden(_meta: &std::fs::Metadata) -> bool {
    false
}

/// Append `incoming` to `queue`, skipping paths already queued and anything beyond
/// `capacity`. Returns `(added, rejected)`.
pub fn merge_into_queue(
    queue: &mut Vec<PathBuf>,
    incoming: Vec<PathBuf>,
    capacity: usize,
) -> (usize, usize) {
    let mut added = 0;
    let mut rejected = 0;
    for path in incoming {
        if queue.contains(&path) {
            continue;
        }
        if queue.len() >= capacity {
            rejected += 1;
            continue;
        }
        queue.push(path);
        added += 1;
    }
    (added, rejected)
}

/// Decode a small preview for image files; other files return `None`.
pub fn prepare_one(path: PathBuf) -> PreparedAttachment {
    let preview = if is_image_path(&path) {
        image::open(&path).ok().map(|img| {
            let rgba = img.to_rgba8();
            let (w, h) = rgba.dimensions();
            let thumb = if w > THUMB_EDGE || h > THUMB_EDGE {
                image::imageops::thumbnail(&rgba, THUMB_EDGE, THUMB_EDGE)
            } else {
                rgba
            };
            let (tw, th) = thumb.dimensions();
            let col = egui::ColorImage::from_rgba_unmultiplied(
                [tw as usize, th as usize],
                thumb.as_raw(),
            );
            (w, h, col)
        })
    } else {
        None
    };
    PreparedAttachment { path, preview }
}

/// Resolve paths into a capped batch with previews. Blocking: call from a worker thread.
pub fn prepare_batch(paths: Vec<PathBuf>) -> PreparedBatch {
    let truncated = paths.len().saturating_sub(MAX_PENDING_ATTACHMENTS);
    let items = paths
        .into_iter()
        .take(MAX_PENDING_ATTACHMENTS)
        .map(prepare_one)
        .collect();
    PreparedBatch { items, truncated }
}

/// Open the native dialog for `mode`. Returns `None` when the user cancels; a chosen
/// folder with no eligible files yields `Some(vec![])`. Blocking: call from a worker thread.
pub fn pick_attachments(mode: PickMode) -> Option<Vec<PathBuf>> {
    let picked = match mode {
        PickMode::Images => pick_native_files(true, true),
        PickMode::Files => pick_native_files(false, true),
        PickMode::Folder => {
            let dir = pick_native_folder()?;
            return Some(list_folder_files(&dir).unwrap_or_else(|e| {
                crate::logger::log_error("gui::pick_folder", &format!("{}: {e}", dir.display()));
                Vec::new()
            }));
        }
    };
    (!picked.is_empty()).then_some(picked)
}

/// Single-file native dialog for settings flows (history import). Blocking.
pub fn pick_single_file() -> Option<PathBuf> {
    pick_native_files(false, false).into_iter().next()
}

/// Copied files on the clipboard (Explorer / Finder / file managers), in clipboard order.
pub fn read_clipboard_file_list() -> Vec<PathBuf> {
    // Finder puts every copied file on the pasteboard as an NSURL; JXA reads them all.
    let script = "ObjC.import('AppKit');\
        var pb = $.NSPasteboard.generalPasteboard;\
        var urls = pb.readObjectsForClassesOptions($([$.NSURL]), $({}));\
        var out = [];\
        if (urls) { for (var i = 0; i < urls.count; i++) {\
          var u = urls.objectAtIndex(i); if (u.isFileURL) out.push(ObjC.unwrap(u.path)); } }\
        out.join('\\n');";
    std::process::Command::new("osascript")
        .args(["-l", "JavaScript", "-e", script])
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| parse_line_paths(&String::from_utf8_lossy(&o.stdout)))
        .unwrap_or_default()
        .into_iter()
        .filter(|p| p.is_file())
        .collect()
}



/// AppleScript `choose file`, optionally multi-select and image-only. Empty on cancel.
fn pick_native_files(images_only: bool, multi: bool) -> Vec<PathBuf> {
    let (prompt, of_type) = if images_only {
        (
            "Chọn hình ảnh để gửi qua Zalo",
            " of type {\"public.image\"}",
        )
    } else {
        ("Chọn tập tin đính kèm để gửi qua Zalo", "")
    };
    let multi_clause = if multi {
        " with multiple selections allowed"
    } else {
        ""
    };
    let script = format!(
        "set fs to (choose file with prompt \"{prompt}\"{of_type}{multi_clause})\n\
         if class of fs is not list then set fs to {{fs}}\n\
         set out to \"\"\n\
         repeat with f in fs\n\
         set out to out & POSIX path of f & linefeed\n\
         end repeat\n\
         return out"
    );
    run_dialog_command("osascript", &["-e", &script]).unwrap_or_default()
}

/// AppleScript `choose folder`; `None` on cancel.
fn pick_native_folder() -> Option<PathBuf> {
    run_dialog_command(
        "osascript",
        &[
            "-e",
            "POSIX path of (choose folder with prompt \"Chọn thư mục để gửi qua Zalo\")",
        ],
    )
    .unwrap_or_default()
    .into_iter()
    .next()
}


/// Run a dialog helper and parse the chosen paths. `None` means the helper is missing or
/// could not open (try another helper); `Some(empty)` means the user cancelled.
fn run_dialog_command(prog: &str, args: &[&str]) -> Option<Vec<PathBuf>> {
    match std::process::Command::new(prog).args(args).output() {
        Ok(out) if out.status.success() => {
            Some(parse_line_paths(&String::from_utf8_lossy(&out.stdout)))
        }
        Ok(out) => {
            let stderr = String::from_utf8_lossy(&out.stderr);
            if dialog_failed_to_open(out.status.code(), &stderr) {
                crate::logger::log_error(
                    "gui::file_dialog",
                    &format!("{prog} failed ({:?}): {}", out.status.code(), stderr.trim()),
                );
                None
            } else {
                Some(Vec::new())
            }
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(e) if e.kind() == std::io::ErrorKind::PermissionDenied => {
            crate::logger::log_error("gui::file_dialog", &format!("{prog}: {e} (permission denied)"));
            None
        }
        Err(e) => {
            crate::logger::log_error("gui::file_dialog", &format!("{prog}: {e}"));
            None
        }
    }
}

/// Whether a non-zero dialog exit is a failure to open rather than a cancel. zenity and
/// kdialog exit with 1 on cancel; any other code, a signal, or a display error means the
/// dialog never appeared.
fn dialog_failed_to_open(code: Option<i32>, stderr: &str) -> bool {
    let stderr = stderr.to_ascii_lowercase();
    const DISPLAY_ERRORS: [&str; 3] = [
        "cannot open display",
        "could not connect to display",
        // GTK's gtk_init failure text, printed by zenity before exiting with status 1.
        "failed to open display",
    ];
    code != Some(1) || DISPLAY_ERRORS.iter().any(|e| stderr.contains(e))
}


#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dialog_cancel_is_not_a_failure() {
        assert!(!dialog_failed_to_open(Some(1), ""));
        assert!(!dialog_failed_to_open(Some(1), "Gtk-WARNING: mapped without a transient parent"));
        assert!(dialog_failed_to_open(Some(1), "(zenity:42): Gtk-WARNING **: cannot open display: :0"));
        assert!(dialog_failed_to_open(Some(1), "(zenity:42): Gtk-WARNING **: Failed to open display"));
        assert!(dialog_failed_to_open(Some(1), "kdialog: could not connect to display"));
        assert!(dialog_failed_to_open(Some(255), ""));
        assert!(dialog_failed_to_open(None, ""));
    }

    #[test]
    fn album_send_order_keeps_photos_together() {
        let p = |s: &str| PathBuf::from(s);
        let queued = vec![p("a.pdf"), p("1.jpg"), p("b.gif"), p("2.png"), p("c.zip")];
        assert_eq!(
            album_send_order(queued),
            vec![p("a.pdf"), p("1.jpg"), p("2.png"), p("b.gif"), p("c.zip")]
        );
        let single = vec![p("a.pdf"), p("1.jpg"), p("b.gif")];
        assert_eq!(album_send_order(single.clone()), single);
    }

    #[test]
    fn line_paths_skip_blank_lines() {
        assert_eq!(
            parse_line_paths("/a/b.png\n\n  /c d/e.pdf  \n"),
            vec![PathBuf::from("/a/b.png"), PathBuf::from("/c d/e.pdf")]
        );
    }

    #[test]
    fn copied_photo_names_are_recognised_as_files() {
        assert!(looks_like_copied_file_names("IMG_2041.HEIC.jpg"));
        assert!(looks_like_copied_file_names("Ảnh chụp màn hình.png\nclip.mov\n"));
        assert!(looks_like_copied_file_names("/Users/me/Pictures/a.jpeg"));
    }

    #[test]
    fn ordinary_pasted_text_stays_text() {
        assert!(!looks_like_copied_file_names(""));
        assert!(!looks_like_copied_file_names("hẹn gặp lúc 7 giờ"));
        assert!(!looks_like_copied_file_names("https://example.com/cat.png"));
        assert!(!looks_like_copied_file_names("xem file report.pdf nhé"));
        assert!(!looks_like_copied_file_names("a.png\nvà đây là chú thích"));
    }

    #[test]
    fn image_extension_detection_is_case_insensitive() {
        assert!(is_image_path(Path::new("x/Y.JPG")));
        assert!(is_image_path(Path::new("a.webp")));
        assert!(!is_image_path(Path::new("a.pdf")));
        assert!(!is_image_path(Path::new("noext")));
    }

    #[test]
    fn album_needs_two_still_photos() {
        let one = vec![PathBuf::from("a.jpg"), PathBuf::from("b.pdf"), PathBuf::from("c.gif")];
        assert_eq!(plan_album_slots(&one), vec![None, None, None]);
        assert!(plan_album_slots(&[]).is_empty());
    }

    #[test]
    fn album_slots_skip_gif_video_and_files() {
        let paths = vec![
            PathBuf::from("1.PNG"),
            PathBuf::from("doc.pdf"),
            PathBuf::from("2.jpeg"),
            PathBuf::from("anim.gif"),
            PathBuf::from("clip.mp4"),
            PathBuf::from("3.webp"),
        ];
        assert_eq!(
            plan_album_slots(&paths),
            vec![Some((0, 3)), None, Some((1, 3)), None, None, Some((2, 3))]
        );
    }

    #[test]
    fn merge_dedupes_and_caps() {
        let mut q = vec![PathBuf::from("a")];
        let (added, rejected) = merge_into_queue(
            &mut q,
            vec![
                PathBuf::from("a"),
                PathBuf::from("b"),
                PathBuf::from("c"),
                PathBuf::from("d"),
            ],
            3,
        );
        assert_eq!((added, rejected), (2, 1));
        assert_eq!(
            q,
            vec![PathBuf::from("a"), PathBuf::from("b"), PathBuf::from("c")]
        );
    }

    #[test]
    fn folder_listing_is_flat_sorted_and_skips_hidden_or_empty() {
        let dir = std::env::temp_dir().join(format!(
            "ctdoz_attach_test_{}_{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        std::fs::create_dir_all(dir.join("sub")).expect("create temp dir");
        std::fs::write(dir.join("b.txt"), b"b").expect("write b");
        std::fs::write(dir.join("A.png"), b"a").expect("write A");
        std::fs::write(dir.join(".hidden"), b"h").expect("write hidden");
        std::fs::write(dir.join("empty.bin"), b"").expect("write empty");
        std::fs::write(dir.join("sub").join("nested.txt"), b"n").expect("write nested");

        let listed = list_folder_files(&dir).expect("list folder");
        let names: Vec<String> = listed
            .iter()
            .map(|p| p.file_name().unwrap().to_string_lossy().into_owned())
            .collect();
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(names, vec!["A.png".to_string(), "b.txt".to_string()]);
    }

    #[test]
    fn folder_listing_errors_on_missing_dir() {
        assert!(list_folder_files(Path::new("/definitely/not/here/ctdoz")).is_err());
    }

    #[test]
    fn prepare_batch_truncates_to_limit() {
        let paths: Vec<PathBuf> = (0..MAX_PENDING_ATTACHMENTS + 7)
            .map(|i| PathBuf::from(format!("missing_{i}.pdf")))
            .collect();
        let batch = prepare_batch(paths);
        assert_eq!(batch.items.len(), MAX_PENDING_ATTACHMENTS);
        assert_eq!(batch.truncated, 7);
        assert!(batch.items.iter().all(|i| i.preview.is_none()));
    }
}
