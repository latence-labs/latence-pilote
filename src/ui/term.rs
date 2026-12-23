//! Terminal ownership: buffered output, raw mode, alternate screen, and guaranteed restore.

use ratatui::backend::CrosstermBackend;
use ratatui::crossterm::cursor::Show;
use ratatui::crossterm::event::{DisableFocusChange, EnableFocusChange};
use ratatui::crossterm::execute;
use ratatui::crossterm::terminal::{
    disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen, SetTitle,
};
use ratatui::Terminal;
use std::io::{self, BufWriter, Stdout};
use std::panic::{self, PanicHookInfo};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread;

const OUTPUT_BUFFER_BYTES: usize = 32 * 1024;

static ACTIVE: AtomicBool = AtomicBool::new(false);
static PANICKED: AtomicBool = AtomicBool::new(false);

pub type Tui = Terminal<CrosstermBackend<BufWriter<Stdout>>>;
type Hook = Arc<dyn Fn(&PanicHookInfo<'_>) + Send + Sync>;

/// Owns the terminal for the lifetime of the UI and restores it on drop or panic.
pub struct TermGuard {
    pub terminal: Tui,
    previous_hook: Hook,
}

impl TermGuard {
    pub fn enter() -> io::Result<Self> {
        // `Stdout`, not `StdoutLock`: holding the lock would deadlock the panic hook and any
        // other thread that prints.
        let writer = BufWriter::with_capacity(OUTPUT_BUFFER_BYTES, io::stdout());
        let terminal = Terminal::new(CrosstermBackend::new(writer))?;

        PANICKED.store(false, Ordering::SeqCst);
        let previous_hook: Hook = Arc::from(panic::take_hook());
        let chained = Arc::clone(&previous_hook);
        panic::set_hook(Box::new(move |info| {
            // A panic on a capture thread also has to give the terminal back, otherwise its
            // message is lost on the alternate screen. The UI loop then exits.
            PANICKED.store(true, Ordering::SeqCst);
            restore();
            chained(info);
        }));

        let mut guard = Self {
            terminal,
            previous_hook,
        };
        ACTIVE.store(true, Ordering::SeqCst);
        enable_raw_mode()?;
        execute!(
            io::stdout(),
            EnterAlternateScreen,
            EnableFocusChange,
            SetTitle("latence-pilote")
        )?;
        guard.terminal.clear()?;
        Ok(guard)
    }
}

impl Drop for TermGuard {
    fn drop(&mut self) {
        restore();
        // Replacing the hook from a panicking thread would abort the process.
        if !thread::panicking() {
            let previous = Arc::clone(&self.previous_hook);
            panic::set_hook(Box::new(move |info| previous(info)));
        }
    }
}

/// `true` once any thread has panicked while the UI owned the terminal.
pub fn panicked() -> bool {
    PANICKED.load(Ordering::SeqCst)
}

/// Gives the terminal back exactly once. Every step is attempted even if one fails.
fn restore() {
    if !ACTIVE.swap(false, Ordering::SeqCst) {
        return;
    }
    let _ = execute!(io::stdout(), DisableFocusChange);
    let _ = execute!(io::stdout(), LeaveAlternateScreen);
    let _ = execute!(io::stdout(), Show);
    let _ = disable_raw_mode();
}
