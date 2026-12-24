use std::io::{BufRead, BufReader};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::Sender;
use std::thread;

use solanum_common::words::t;

use crate::Heard;

const PROGRAM: &str = "swayidle";
pub const SECONDS: u64 = 120;
const AWAY: &str = "away";
const BACK: &str = "back";
const NOTHING: &str = "/dev/null";

pub struct Idle(Child);

impl Drop for Idle {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

pub fn follow(tell: Sender<Heard>) -> Result<Idle, String> {
    let (away, back) = (format!("echo {AWAY}"), format!("echo {BACK}"));
    let seconds = SECONDS.to_string();
    let args = ["-C", NOTHING, "timeout", &seconds, &away, "resume", &back];
    let failed = |error: std::io::Error| t("%s didn't start: %s", &[&PROGRAM, &error]);
    let mut child = Command::new(PROGRAM)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .spawn()
        .map_err(failed)?;
    let said = child.stdout.take();
    let idle = Idle(child);
    let read = move || {
        let lines = said
            .into_iter()
            .flat_map(|said| BufReader::new(said).lines());
        for line in lines.map_while(Result::ok) {
            let heard = match line.trim() {
                AWAY => Heard::Away,
                BACK => Heard::Back,
                _ => continue,
            };
            if tell.send(heard).is_err() {
                return;
            }
        }
        let _ = tell.send(Heard::Silent);
    };
    thread::Builder::new()
        .name("idle".to_string())
        .spawn(read)
        .map_err(failed)?;
    Ok(idle)
}
