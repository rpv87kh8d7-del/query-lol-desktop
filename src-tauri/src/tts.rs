// Text-to-speech for time-critical in-game audio cues.
// macOS uses the built-in `say` command; Windows uses SAPI via PowerShell.
// Errors are swallowed silently — TTS is best-effort and must never block gameplay.
//
// Cues are spoken one at a time (fork): `speak` only queues the text, and a
// single worker thread speaks each cue and waits for it to finish before the
// next. Before, every cue started its own speech process at once, so two cues
// fired close together talked over each other. A cue that has waited too long
// is dropped (it would be stale by then), a cue already waiting is not queued
// twice, and the queue keeps only the newest few.

use std::collections::VecDeque;
use std::sync::{Condvar, Mutex, OnceLock};
use std::time::{Duration, Instant};

/// A cue that has waited this long in the queue is no longer said.
const MAX_WAIT: Duration = Duration::from_secs(8);
/// At most this many cues wait; a new one pushes out the oldest.
const MAX_QUEUED: usize = 3;
/// A speech process still running after this long is stopped.
const MAX_SPEAK: Duration = Duration::from_secs(15);

// Default English voice. Samantha is shipped with all modern macOS by default.
// User can override by setting QUERYLOL_TTS_VOICE env var (e.g. "Daniel" for UK).
#[cfg(target_os = "macos")]
const MACOS_VOICE: &str = "Samantha";

/// The waiting cues, in order. Kept apart from the worker so it can be tested.
#[derive(Default)]
struct CueQueue {
    items: VecDeque<(String, u8, Instant)>,
}

impl CueQueue {
    /// Queues a cue. Returns false when the same text is already waiting.
    fn push(&mut self, text: String, volume: u8, now: Instant) -> bool {
        if self.items.iter().any(|(t, _, _)| *t == text) {
            return false;
        }
        while self.items.len() >= MAX_QUEUED {
            self.items.pop_front();
        }
        self.items.push_back((text, volume, now));
        true
    }

    /// The next cue still worth saying, dropping any that waited too long.
    fn pop(&mut self, now: Instant) -> Option<(String, u8)> {
        while let Some((text, volume, queued)) = self.items.pop_front() {
            if now.duration_since(queued) <= MAX_WAIT {
                return Some((text, volume));
            }
        }
        None
    }
}

struct Speaker {
    queue: Mutex<CueQueue>,
    ready: Condvar,
}

fn speaker() -> &'static Speaker {
    static SPEAKER: OnceLock<&'static Speaker> = OnceLock::new();
    SPEAKER.get_or_init(|| {
        let s: &'static Speaker = Box::leak(Box::new(Speaker {
            queue: Mutex::new(CueQueue::default()),
            ready: Condvar::new(),
        }));
        let _ = std::thread::Builder::new()
            .name("tts".into())
            .spawn(move || loop {
                let (text, volume) = {
                    let mut q = s.queue.lock().unwrap_or_else(|e| e.into_inner());
                    loop {
                        if let Some(t) = q.pop(Instant::now()) {
                            break t;
                        }
                        q = s.ready.wait(q).unwrap_or_else(|e| e.into_inner());
                    }
                };
                speak_now(&text, volume);
            });
        s
    })
}

/// Queues a cue to be spoken, at `volume` 0-100, after any cue that is
/// already playing.
pub fn speak(text: &str, volume: u8) {
    let text = sanitize(text);
    if text.is_empty() || volume == 0 || !cfg!(any(target_os = "macos", target_os = "windows")) {
        return;
    }
    let s = speaker();
    let queued = s
        .queue
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .push(text, volume.min(100), Instant::now());
    if queued {
        s.ready.notify_one();
    }
}

/// Runs the speech process and waits for it to finish (or MAX_SPEAK).
#[cfg_attr(not(any(target_os = "macos", target_os = "windows")), allow(dead_code))]
fn wait_for(child: std::io::Result<std::process::Child>) {
    let Ok(mut child) = child else { return };
    let start = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(_)) | Err(_) => return,
            Ok(None) if start.elapsed() > MAX_SPEAK => {
                let _ = child.kill();
                let _ = child.wait();
                return;
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(50)),
        }
    }
}

#[cfg(target_os = "macos")]
fn speak_now(text: &str, volume: u8) {
    use std::process::Command;
    let voice = std::env::var("QUERYLOL_TTS_VOICE").unwrap_or_else(|_| MACOS_VOICE.to_string());
    wait_for(
        Command::new("say")
            .args(["-v", &voice, "-r", "220"])
            .arg(format!("[[volm {:.2}]] {text}", volume as f32 / 100.0))
            .spawn(),
    );
}

#[cfg(target_os = "windows")]
fn speak_now(text: &str, volume: u8) {
    use std::process::Command;
    // Escape single quotes for PowerShell string literal
    let escaped = text.replace('\'', "''");
    // Force an en-US voice if one is installed; fall back to default voice otherwise.
    let script = format!(
        "Add-Type -AssemblyName System.Speech; \
         $s = New-Object System.Speech.Synthesis.SpeechSynthesizer; \
         $s.Rate = 2; $s.Volume = {}; \
         try {{ $s.SelectVoiceByHints([System.Speech.Synthesis.VoiceGender]::Female, [System.Speech.Synthesis.VoiceAge]::Adult, 0, (New-Object System.Globalization.CultureInfo 'en-US')) }} catch {{}}; \
         $s.Speak('{}')",
        volume, escaped
    );
    // CREATE_NO_WINDOW (0x08000000): never create a console window for the
    // child process. Without this, launching powershell.exe briefly spawns a
    // conhost window that steals focus — which kicks fullscreen games out of
    // exclusive fullscreen mode. `-WindowStyle Hidden` is NOT enough: it only
    // hides the window after it has already been created and grabbed focus.
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    wait_for(
        Command::new("powershell")
            .args(["-NoProfile", "-WindowStyle", "Hidden", "-Command", &script])
            .creation_flags(CREATE_NO_WINDOW)
            .spawn(),
    );
}

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
fn speak_now(_text: &str, _volume: u8) {
    // Unsupported platform — no-op
}

// Strip control chars and limit length to keep audio short and avoid command injection vectors.
fn sanitize(text: &str) -> String {
    text.chars()
        .filter(|c| !c.is_control())
        .take(120)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cues_come_out_one_at_a_time_in_order() {
        let now = Instant::now();
        let mut q = CueQueue::default();
        assert!(q.push("Recall ready".into(), 100, now));
        assert!(q.push("Dragon spawning in 30 seconds".into(), 100, now));
        assert_eq!(q.pop(now).map(|c| c.0).as_deref(), Some("Recall ready"));
        assert_eq!(q.pop(now).map(|c| c.0).as_deref(), Some("Dragon spawning in 30 seconds"));
        assert_eq!(q.pop(now), None);
    }

    #[test]
    fn same_cue_is_not_queued_twice() {
        let now = Instant::now();
        let mut q = CueQueue::default();
        assert!(q.push("Place wards".into(), 100, now));
        assert!(!q.push("Place wards".into(), 100, now));
        assert_eq!(q.pop(now).map(|c| c.0).as_deref(), Some("Place wards"));
        assert_eq!(q.pop(now), None);
    }

    #[test]
    fn stale_cues_are_dropped() {
        let start = Instant::now();
        let mut q = CueQueue::default();
        q.push("Old".into(), 100, start);
        q.push("New".into(), 100, start + MAX_WAIT);
        assert_eq!(q.pop(start + MAX_WAIT + Duration::from_secs(1)).map(|c| c.0).as_deref(), Some("New"));
    }

    #[test]
    fn queue_keeps_only_the_newest() {
        let now = Instant::now();
        let mut q = CueQueue::default();
        for t in ["a", "b", "c", "d"] {
            q.push(t.into(), 100, now);
        }
        assert_eq!(q.pop(now).map(|c| c.0).as_deref(), Some("b"));
    }
}
