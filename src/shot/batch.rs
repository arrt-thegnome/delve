//! `delve shot --batch`: many shots from stdin on one GPU (moved out of
//! `shot.rs` in 10.10b-1b to make room, behaviour unchanged).

use super::{batch_shot, ShotPicture, Shooter};

/// The shots `delve shot --batch` reads: arguments each ended by a NUL,
/// a shot ended by an empty one.
fn batch_shots(input: &[u8]) -> Result<Vec<Vec<String>>, String> {
    let mut shots = Vec::new();
    let mut args = Vec::new();
    let mut rest = input;
    while !rest.is_empty() {
        let end = rest.iter().position(|&b| b == 0).ok_or("shot --batch: the input doesn't end with a NUL (each argument ends with one)")?;
        let arg = std::str::from_utf8(&rest[..end]).map_err(|_| "shot --batch: an argument isn't UTF-8")?;
        rest = &rest[end + 1..];
        if arg.is_empty() {
            shots.push(std::mem::take(&mut args));
        } else {
            args.push(arg.to_string());
        }
    }
    if !args.is_empty() {
        return Err("shot --batch: the last shot has no empty argument (a second NUL) after it".into());
    }
    Ok(shots)
}

/// `delve shot --batch`: the shots on stdin drawn one by one on one GPU,
/// their pictures written by a few threads (at most `2 × workers` waiting,
/// so memory stays small). A failed shot is said and the rest go on.
pub(super) fn shot_batch() -> Result<bool, String> {
    use std::io::Read;
    use std::sync::atomic::{AtomicUsize, Ordering};
    let mut input = Vec::new();
    std::io::stdin().read_to_end(&mut input).map_err(|e| format!("shot --batch: stdin can't be read: {e}"))?;
    let shots = batch_shots(&input)?;
    let workers = std::thread::available_parallelism().map_or(2, |n| n.get()).clamp(1, 4);
    let failed = AtomicUsize::new(0);
    let mut shooter = Shooter::default();
    let (send, receive) = std::sync::mpsc::sync_channel::<ShotPicture>(workers);
    let receive = std::sync::Mutex::new(receive);
    std::thread::scope(|scope| {
        let (receive, failed) = (&receive, &failed);
        for _ in 0..workers {
            scope.spawn(move || loop {
                let next = receive.lock().map_err(|_| ()).and_then(|r| r.recv().map_err(|_| ()));
                let Ok(picture) = next else { break };
                match picture.save() {
                    Ok(()) => println!("{}", picture.out.display()),
                    Err(error) => {
                        eprintln!("delve: {error}");
                        failed.fetch_add(1, Ordering::Relaxed);
                    }
                }
            });
        }
        for args in &shots {
            let drawn = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| batch_shot(args, &mut shooter))).unwrap_or_else(|_| Err("it panicked".into()));
            match drawn {
                Ok(picture) => {
                    if send.send(picture).is_err() {
                        failed.fetch_add(1, Ordering::Relaxed);
                    }
                }
                Err(error) => {
                    eprintln!("delve: the shot failed (delve shot {}): {error}", args.join(" "));
                    failed.fetch_add(1, Ordering::Relaxed);
                }
            }
        }
        drop(send);
    });
    let failed = failed.into_inner();
    if failed > 0 {
        eprintln!("delve: shot --batch: {failed} of {} shots failed", shots.len());
    }
    Ok(failed == 0)
}

