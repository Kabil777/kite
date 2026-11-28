use notify::{Config, Event, RecommendedWatcher, RecursiveMode, Watcher};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::channel;
use std::sync::Arc;
use std::thread;

pub struct ConfigWatcher {
    dirty: Arc<AtomicBool>,
    _watcher: RecommendedWatcher,
}

impl ConfigWatcher {
    pub fn spawn() -> Option<Self> {
        let config_path = crate::config::get_config_path();
        let parent_dir = config_path.parent()?.to_path_buf();
        if !parent_dir.exists() {
            let _ = std::fs::create_dir_all(&parent_dir);
        }

        let dirty = Arc::new(AtomicBool::new(false));
        let dirty_writer = Arc::clone(&dirty);

        let (tx, rx) = channel::<notify::Result<Event>>();
        let mut watcher = match RecommendedWatcher::new(tx, Config::default()) {
            Ok(w) => w,
            Err(e) => {
                eprintln!("KITE: failed to create file watcher: {e}");
                return None;
            }
        };

        if let Err(e) = watcher.watch(&parent_dir, RecursiveMode::NonRecursive) {
            eprintln!("KITE: failed to watch config directory: {e}");
            return None;
        }

        // Background thread listens for inotify events
        thread::spawn(move || {
            while let Ok(res) = rx.recv() {
                if let Ok(event) = res {
                    let affects_config = event.paths.iter().any(|p| {
                        p.file_name().map(|n| n == "config.yaml").unwrap_or(false)
                    });
                    if affects_config {
                        dirty_writer.store(true, Ordering::SeqCst);
                    }
                }
            }
        });

        Some(Self {
            dirty,
            _watcher: watcher,
        })
    }

    pub fn poll_dirty(&self) -> bool {
        self.dirty.swap(false, Ordering::SeqCst)
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn test_watcher_creation() {
        // Can be instantiated in tests
    }
}
