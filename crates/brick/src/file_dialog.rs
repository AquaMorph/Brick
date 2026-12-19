//! The system's dialogs for choosing files and folders, kept open without
//! holding up Brick. A dialog waited on where Brick draws its window stops it
//! answering the desktop, which offers to end it as hung once the dialog has
//! been open a few seconds.

use std::future::Future;
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::thread;

use eframe::egui;
use rfd::{AsyncFileDialog, FileHandle};

/// A dialog that is open, whose answer is taken with [`Pending::poll`].
pub struct Pending<T> {
    answer: Receiver<Option<T>>,
}

impl<T: Send + 'static> Pending<T> {
    /// Waits for `dialog` away from the window, which is drawn again once it
    /// is answered. The dialog is made where it is called, on the thread that
    /// draws the window, as some systems need.
    fn spawn(
        ctx: &egui::Context,
        dialog: impl Future<Output = Option<T>> + Send + 'static,
    ) -> Self {
        let (sender, answer) = mpsc::channel();
        let ctx = ctx.clone();
        thread::spawn(move || {
            let _ = sender.send(futures_executor::block_on(dialog));
            ctx.request_repaint();
        });
        Self { answer }
    }

    /// `None` while the dialog is open, then what was chosen, `Some(None)`
    /// when it was canceled.
    pub fn poll(&mut self) -> Option<Option<T>> {
        match self.answer.try_recv() {
            Ok(answer) => Some(answer),
            Err(TryRecvError::Empty) => None,
            Err(TryRecvError::Disconnected) => Some(None),
        }
    }
}

/// Takes the answer of the dialog in `slot`, if there is one, leaving the
/// slot empty once the dialog is closed.
pub fn take<T: Send + 'static>(slot: &mut Option<Pending<T>>) -> Option<T> {
    let answer = slot.as_mut()?.poll()?;
    *slot = None;
    answer
}

fn path(file: FileHandle) -> PathBuf {
    file.path().to_path_buf()
}

pub fn pick_folder(ctx: &egui::Context, dialog: AsyncFileDialog) -> Pending<PathBuf> {
    let picked = dialog.pick_folder();
    Pending::spawn(ctx, async move { picked.await.map(path) })
}

pub fn pick_file(ctx: &egui::Context, dialog: AsyncFileDialog) -> Pending<PathBuf> {
    let picked = dialog.pick_file();
    Pending::spawn(ctx, async move { picked.await.map(path) })
}

pub fn save_file(ctx: &egui::Context, dialog: AsyncFileDialog) -> Pending<PathBuf> {
    let picked = dialog.save_file();
    Pending::spawn(ctx, async move { picked.await.map(path) })
}

pub fn pick_files(ctx: &egui::Context, dialog: AsyncFileDialog) -> Pending<Vec<PathBuf>> {
    let picked = dialog.pick_files();
    Pending::spawn(ctx, async move {
        picked
            .await
            .map(|files| files.into_iter().map(path).collect())
    })
}
