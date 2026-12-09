//! Observe when Lake's v4.35 Comparator reopens the challenge export to
//! parse it. Both exports are already written at this point. The sandbox
//! and Comparator commands run as usual, and no export content is read here.
use rustix::fs::inotify::{self, CreateFlags, ReadFlags, WatchFlags};
use std::{ffi::CString, io, mem::MaybeUninit, os::fd::OwnedFd, path::Path};
use tokio::io::{Interest, unix::AsyncFd};

pub(super) struct ExportWatch(AsyncFd<OwnedFd>);

impl ExportWatch {
    pub(super) fn new(path: &Path) -> io::Result<Self> {
        let fd = inotify::init(CreateFlags::CLOEXEC | CreateFlags::NONBLOCK)?;
        inotify::add_watch(&fd, path, WatchFlags::CREATE | WatchFlags::OPEN)?;
        // SAFETY: The unique OwnedFd stays open and keeps the same identity
        // for the lifetime of the registration.
        let fd = unsafe { AsyncFd::register_with_interest(fd, Interest::READABLE) }
            .map_err(|failure| failure.into_parts().1)?;
        Ok(Self(fd))
    }

    pub(super) async fn comparison_started(self) -> io::Result<()> {
        let mut challenge: Option<CString> = None;
        let mut solution_created = false;
        let mut buffer = [MaybeUninit::uninit(); 4096];
        loop {
            let mut ready = self.0.readable().await?;
            let result = ready.try_io(|fd| {
                let mut reader = inotify::Reader::new(fd.get_ref(), &mut buffer);
                loop {
                    let event = reader.next()?;
                    let Some(name) = event.file_name() else {
                        continue;
                    };
                    if !name.to_bytes().starts_with(b"tmp.") {
                        continue;
                    }
                    if event.events().contains(ReadFlags::CREATE) {
                        if challenge.is_none() {
                            challenge = Some(name.to_owned());
                        } else {
                            solution_created = true;
                        }
                    } else if solution_created
                        && challenge.as_deref() == Some(name)
                        && event.events().contains(ReadFlags::OPEN)
                    {
                        return Ok(());
                    }
                }
            });
            if let Ok(result) = result {
                return result;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs::File;
    use std::time::Duration;

    #[tokio::test]
    async fn observes_challenge_reopen_after_both_exports_exist() {
        let dir = tempfile::tempdir().unwrap();
        let watch = ExportWatch::new(dir.path()).unwrap();
        let challenge = dir.path().join("tmp.challenge");
        let _challenge = File::create(&challenge).unwrap();
        let _solution = File::create(dir.path().join("tmp.solution")).unwrap();
        let _compare = File::open(challenge).unwrap();
        tokio::time::timeout(Duration::from_secs(1), watch.comparison_started())
            .await
            .unwrap()
            .unwrap();
    }
}
