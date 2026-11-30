//! Reads page text for copy, moving long reads off the UI frame.
//!
//! The attached [`Waker`] requests a frame when ready; [`PageCopy::poll`]
//! returns text for the front end to place on the clipboard.

use std::sync::Arc;
use std::sync::mpsc::{Receiver, TryRecvError, channel};

use mareader_session::Document;

use crate::session::Waker;
use crate::toast::Toast;

/// Pages this few, or a book's, are read in the frame.
const INLINE: usize = 4;

/// The one copy being read; a newer one replaces it. No `Debug`: a [`Waker`]
/// is a closure, and `Sounds` drops the derive for the same reason.
pub struct PageCopy {
    reading: Option<Receiver<Copied>>,
    /// Asks the window for a frame when a copy lands; a no-op until attached.
    waker: Waker,
}

/// What the helper thread finished reading.
#[derive(Debug)]
struct Copied {
    text: String,
    pages: usize,
}

/// A read copy and the toast that reports it.
#[derive(Debug)]
pub struct Read {
    /// The pages' text, for the window to put on the clipboard.
    pub text: String,
    /// What the reader is told; the window pushes it.
    pub toast: Toast,
}

impl Default for PageCopy {
    fn default() -> Self {
        Self {
            reading: None,
            waker: Arc::new(|| {}),
        }
    }
}

impl PageCopy {
    /// Keeps `waker` to ask for a frame when a copy lands.
    pub fn attach(&mut self, waker: Waker) {
        self.waker = waker;
    }

    /// Whether a page-copy helper is still reading pages.
    pub fn busy(&self) -> bool {
        self.reading.is_some()
    }

    /// Starts reading `pages` of `document`, to copy them once read.
    pub fn start(&mut self, document: Arc<Document>, pages: Vec<usize>) {
        let (tx, rx) = channel();
        let inline = pages.len() <= INLINE || document.is_reflowable();
        let wake = Arc::clone(&self.waker);
        let work = move || {
            let copied = Copied {
                text: joined(&document, &pages),
                pages: pages.len(),
            };
            let _ = tx.send(copied);
            wake();
        };
        if inline || cfg!(target_arch = "wasm32") {
            work();
        } else {
            let named = std::thread::Builder::new().name("page-copy".into());
            // Unspawned, the copy just never lands.
            let _ = named.spawn(work);
        }
        self.reading = Some(rx);
    }

    /// The copy that finished, with the toast that reports it.
    pub fn poll(&mut self) -> Option<Read> {
        let copied = match self.reading.as_ref()?.try_recv() {
            Ok(copied) => copied,
            Err(TryRecvError::Empty) => return None,
            Err(TryRecvError::Disconnected) => {
                self.reading = None;
                return Some(Read {
                    text: String::new(),
                    toast: Toast::error("Couldn't read those pages"),
                });
            }
        };
        self.reading = None;
        if copied.text.is_empty() {
            return Some(Read {
                text: String::new(),
                toast: Toast::warning("No text to copy on these pages"),
            });
        }
        let toast = Toast::info(match copied.pages {
            1 => "Copied the page's text".to_owned(),
            n => format!("Copied the text of {n} pages"),
        });
        Some(Read {
            text: copied.text,
            toast,
        })
    }
}

/// The pages' text in order, a blank line between pages.
fn joined(document: &Document, pages: &[usize]) -> String {
    let texts = pages.iter().filter_map(|&page| {
        let layer = document.text_layer(page).ok()?;
        let text = layer.text.text(0..layer.text.len());
        let text = text.trim();
        (!text.is_empty()).then(|| text.to_owned())
    });
    texts.collect::<Vec<_>>().join("\n\n")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sample;
    use crate::testing::{TRIES, WAIT, asked, waited, wakes};

    /// Waits for the worker's result without assuming a frame count.
    fn landed(copy: &mut PageCopy) -> Option<Read> {
        for _ in 0..TRIES {
            if let Some(read) = copy.poll() {
                return Some(read);
            }
            std::thread::sleep(WAIT);
        }
        None
    }

    #[test]
    fn a_page_or_fewer_is_copied_in_the_frame_that_asked() {
        let (_, document) = sample::book(2).unwrap();
        let mut copy = PageCopy::default();
        copy.start(Arc::clone(&document), vec![0]);
        let read = copy.poll().expect("a page or fewer is read here");
        assert!(read.text.contains("Page 1 of 2"), "the page is in it");
        assert_eq!(read.toast.message, "Copied the page's text");
        assert!(copy.poll().is_none(), "one copy lands once");
    }

    #[test]
    fn a_whole_book_is_copied_off_the_frame_that_asked() {
        let (_, document) = sample::book(6).unwrap();
        let (wake, kept) = asked();
        let mut copy = PageCopy::default();
        copy.attach(wake);
        copy.start(Arc::clone(&document), (0..6).collect());
        let read = landed(&mut copy).expect("a book's copy lands");
        assert_eq!(read.toast.message, "Copied the text of 6 pages");
        let found = read.text.matches("Sphinx of black quartz").count();
        assert_eq!(found, 6, "every page's text is in the copy");
        assert!(waited(|| wakes(&kept) > 0), "a frame was asked for");
    }

    #[test]
    fn pages_without_text_say_that_there_is_nothing_to_copy() {
        let (_, document) = sample::book(1).unwrap();
        let mut copy = PageCopy::default();
        copy.start(Arc::clone(&document), vec![40]);
        let read = copy.poll().expect("a page or fewer is read here");
        assert!(read.text.is_empty(), "page 40 of one page has no text");
        assert_eq!(read.toast.message, "No text to copy on these pages");
    }

    #[test]
    fn a_newer_copy_replaces_the_one_being_read() {
        let (_, document) = sample::book(2).unwrap();
        let mut copy = PageCopy::default();
        copy.start(Arc::clone(&document), vec![1]);
        copy.start(Arc::clone(&document), vec![0]);
        let read = copy.poll().expect("a page or fewer is read here");
        assert!(read.text.contains("Page 1 of 2"), "the newer is kept");
        assert!(!read.text.contains("Page 2 of 2"), "the older one went");
        assert_eq!(read.toast.message, "Copied the page's text");
    }
}
