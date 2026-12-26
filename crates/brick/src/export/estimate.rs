//! How much room the export shown takes, worked out in the background before
//! it is written, and how much the destination has (EX13).

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver};
use std::thread;
use std::time::{Duration, Instant};

use eframe::egui;

use brick_export::estimate::{Size, free_space, measure};
use brick_export::{Format, Options, Plan};

/// How often the free space at the destination is looked at again.
const FREE_SPACE_EVERY: Duration = Duration::from_secs(2);

type Key = (Arc<Plan>, Options);

/// The size of the export last asked for, worked out in the background.
#[derive(Default)]
pub struct Estimate {
    key: Option<Key>,
    size: Option<Size>,
    working: Option<Receiver<Option<Size>>>,
    /// Tells the thread working out an export no longer asked for to stop.
    cancel: Arc<AtomicBool>,
    free: Option<(PathBuf, Instant, Option<u64>)>,
}

impl Estimate {
    /// The size of writing `plan` with `options`, once it is known.
    /// Asking for another export starts working it out again.
    pub fn size(
        &mut self,
        ctx: &egui::Context,
        plan: &Arc<Plan>,
        options: Options,
    ) -> Option<Size> {
        // The height only changes JPEG and PNG frames.
        let options = match options.format {
            Format::Original => Options {
                height: None,
                ..options
            },
            Format::Jpeg | Format::Png => options,
        };
        let same = self
            .key
            .as_ref()
            .is_some_and(|(cached, o)| *o == options && Arc::ptr_eq(cached, plan));
        if !same {
            self.cancel.store(true, Ordering::Relaxed);
            let cancel = Arc::new(AtomicBool::new(false));
            self.cancel = Arc::clone(&cancel);
            self.key = Some((Arc::clone(plan), options));
            self.size = None;
            let (sender, receiver) = mpsc::channel();
            self.working = Some(receiver);
            let plan = Arc::clone(plan);
            let ctx = ctx.clone();
            thread::spawn(move || {
                let size =
                    brick_background::guarded(|| measure(&plan.frames, options, &cancel), |_| None);
                if !cancel.load(Ordering::Relaxed) {
                    let _ = sender.send(size);
                    ctx.request_repaint();
                }
            });
        }
        if let Some(receiver) = &self.working
            && let Ok(size) = receiver.try_recv()
        {
            self.size = size;
            self.working = None;
        }
        self.size
    }

    /// Whether the size is still being worked out.
    pub fn is_working(&self) -> bool {
        self.working.is_some()
    }

    /// The space free where `dest` is, or would be, made. Looked at again
    /// every few seconds, as other programs use the disk too.
    pub fn free_space(&mut self, dest: &Path) -> Option<u64> {
        if let Some((path, when, free)) = &self.free
            && path == dest
            && when.elapsed() < FREE_SPACE_EVERY
        {
            return *free;
        }
        let free = free_space(dest);
        self.free = Some((dest.to_owned(), Instant::now(), free));
        free
    }
}

impl Drop for Estimate {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
}

/// A number of bytes as people read it: "820 KB", "1.4 GB".
pub fn format_bytes(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1000.0 && unit < UNITS.len() - 1 {
        value /= 1000.0;
        unit += 1;
    }
    let number = if unit == 0 || value >= 100.0 {
        format!("{value:.0}")
    } else {
        format!("{value:.1}")
    };
    t!("export-bytes", number = number, unit = UNITS[unit])
}

#[cfg(test)]
mod tests {
    use super::*;
    use brick_export::Source;

    fn source(name: &str) -> Source {
        Source {
            orientation: Default::default(),
            high_res: PathBuf::from(name),
            full: None,
        }
    }

    #[test]
    fn bytes_read_as_people_say_them() {
        assert_eq!(format_bytes(0), "0 B");
        assert_eq!(format_bytes(999), "999 B");
        assert_eq!(format_bytes(1_400), "1.4 KB");
        assert_eq!(format_bytes(820_000), "820 KB");
        assert_eq!(format_bytes(12_345_678), "12.3 MB");
        assert_eq!(format_bytes(1_400_000_000), "1.4 GB");
    }

    #[test]
    fn only_an_exact_shortfall_disables_export() {
        use crate::{export::ExportTab, ui_test};
        use brick_project::{FrameRate, Project};
        let dir = tempfile::tempdir().unwrap();
        let project =
            Project::create(&dir.path().join("Film"), "Film", FrameRate::default()).unwrap();
        let dest = dir.path().join("Frames");
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        let plan = Arc::new(Plan {
            frames: vec![source("frame.jpg")],
            ..Default::default()
        });
        // Supply the cached estimates directly. No disk needs filling.
        for (size, disabled) in [
            (Size::Exact(101), true),
            (Size::Exact(100), false),
            (Size::About(101), false),
        ] {
            let mut tab = ExportTab {
                dest: dest.display().to_string(),
                ..Default::default()
            };
            tab.estimate.key = Some((plan.clone(), tab.options));
            tab.estimate.size = Some(size);
            tab.estimate.free = Some((dest.clone(), Instant::now(), Some(100)));
            let mut errors = vec![];
            let output = crate::ui_test::run(&ctx, Default::default(), |ui| {
                tab.export_button(ui, &project, &plan, &mut errors);
            });
            assert_eq!(
                ui_test::named(&ctx, &output, &t!("export-start")).disabled,
                disabled,
                "{size:?}"
            );
            assert!(errors.is_empty());
        }
    }
}
