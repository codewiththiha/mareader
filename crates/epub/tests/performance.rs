//! Opt-in timing against a supplied EPUB, runnable on the GitLab CI runner.
use std::env;
use std::fs;
use std::sync::Arc;
use std::time::{Duration, Instant};

use mareader_epub::{OpenBook, OpenStep};
use mareader_reflow::Typography;

/// Run with `MAREADER_PERF_EPUB` and `--ignored --nocapture`.
#[test]
#[ignore = "manual EPUB profiling; requires MAREADER_PERF_EPUB"]
fn supplied_epub_open_and_page_render_costs() -> Result<(), Box<dyn std::error::Error>> {
    let path = env::var("MAREADER_PERF_EPUB")?;
    let bytes = Arc::new(fs::read(&path)?);
    let bytes_len = bytes.len();
    let started = Instant::now();
    let mut opening = OpenBook::new(bytes, &Typography::default(), None)?;
    let init = started.elapsed();
    let mut step_times = Vec::new();
    let book = loop {
        let started = Instant::now();
        let step = opening.step()?;
        step_times.push(started.elapsed());
        match step {
            OpenStep::Complete(book) => break book,
            OpenStep::Continue => {}
            OpenStep::Preview(_) => return Err("unexpected preview without a target".into()),
        }
    };
    let pages = book.page_count();
    let max_step = step_times.iter().copied().max().unwrap_or(Duration::ZERO);
    let total_open: Duration = step_times.iter().copied().sum();
    println!(
        "EPUB_OPEN bytes={} blocks={} pages={} fixed_pages={} init_ms={} steps={} max_step_ms={} total_ms={}",
        bytes_len,
        book.blocks().len(),
        pages,
        (0..pages).filter(|&p| book.fixed(p)).count(),
        init.as_millis(),
        step_times.len(),
        max_step.as_millis(),
        total_open.as_millis(),
    );
    for scale in [1.0, 2.0] {
        let mut times = Vec::with_capacity(pages);
        let mut rendered = 0usize;
        for page in 0..pages {
            let (width, height) = book.size(page);
            let region = [
                0,
                0,
                (width * scale).ceil() as u32,
                (height * scale).ceil() as u32,
            ];
            let started = Instant::now();
            if book.render(page, scale, region).is_some() {
                rendered += 1;
            }
            times.push(started.elapsed());
        }
        let first = times.first().copied().unwrap_or(Duration::ZERO);
        let total: Duration = times.iter().copied().sum();
        let max = times.iter().copied().max().unwrap_or(Duration::ZERO);
        let mut slow: Vec<_> = times.iter().enumerate().collect();
        slow.sort_by_key(|(_, elapsed)| std::cmp::Reverse(elapsed.as_millis()));
        let slow = slow
            .iter()
            .take(5)
            .map(|(page, elapsed)| format!("{page}:{}ms", elapsed.as_millis()))
            .collect::<Vec<_>>()
            .join(",");
        println!(
            "EPUB_RENDER scale={} first_ms={} total_ms={} max_page_ms={} slow_pages={} rendered={}",
            scale,
            first.as_millis(),
            total.as_millis(),
            max.as_millis(),
            slow,
            rendered,
        );
        assert_eq!(rendered, pages, "every page should render at scale {scale}");
    }
    Ok(())
}
