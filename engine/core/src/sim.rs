//! Simulated SR6: accepts TCode lines and records them instead of moving anything.
//! Used for testing features before they touch the real device.

use std::fs::{File, OpenOptions};
use std::io::{BufWriter, Write};
use std::path::Path;

pub struct SimDevice {
    log: Option<BufWriter<File>>,
    lines_sent: u64,
    last_line: Option<String>,
}

impl SimDevice {
    /// `log_path`: file to append every command to, or None to keep only counts.
    pub fn open(log_path: Option<&Path>) -> std::io::Result<SimDevice> {
        let log = match log_path {
            Some(p) => {
                if let Some(dir) = p.parent() {
                    std::fs::create_dir_all(dir)?;
                }
                Some(BufWriter::new(
                    OpenOptions::new().create(true).append(true).open(p)?,
                ))
            }
            None => None,
        };
        Ok(SimDevice {
            log,
            lines_sent: 0,
            last_line: None,
        })
    }

    /// Replies the simulated device gives to handshake requests.
    pub fn reply(&self, request: &str) -> Option<&'static str> {
        match request.trim() {
            "D0" => Some("Galaxis Funscripter simulated SR6"),
            "D1" => Some("TCode v0.3"),
            "D2" => Some("L0 L1 L2 R0 R1 R2 V0 A1"),
            _ => None,
        }
    }

    pub fn send(&mut self, time_ms: f64, line: &str) -> std::io::Result<()> {
        self.lines_sent += 1;
        self.last_line = Some(line.trim_end().to_string());
        if let Some(w) = self.log.as_mut() {
            writeln!(w, "{:>10.1} ms  {}", time_ms, line.trim_end())?;
        }
        Ok(())
    }

    pub fn flush(&mut self) -> std::io::Result<()> {
        if let Some(w) = self.log.as_mut() {
            w.flush()?;
        }
        Ok(())
    }

    pub fn lines_sent(&self) -> u64 {
        self.lines_sent
    }

    pub fn last_line(&self) -> Option<&str> {
        self.last_line.as_deref()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn records_lines_to_log_file() {
        let dir = std::env::temp_dir().join(format!("galaxy-sim-{}", std::process::id()));
        let path = dir.join("sim.log");
        let _ = std::fs::remove_file(&path);
        let mut d = SimDevice::open(Some(&path)).unwrap();
        d.send(0.0, "L05000\n").unwrap();
        d.send(16.7, "L05100 R05000\n").unwrap();
        d.flush().unwrap();
        assert_eq!(d.lines_sent(), 2);
        assert_eq!(d.last_line(), Some("L05100 R05000"));
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains("L05000"));
        assert!(text.contains("16.7 ms  L05100 R05000"));
    }

    #[test]
    fn answers_handshake() {
        let d = SimDevice::open(None).unwrap();
        assert_eq!(d.reply("D1\n"), Some("TCode v0.3"));
        assert!(d.reply("D2").unwrap().contains("R2"));
        assert_eq!(d.reply("X9"), None);
    }
}
