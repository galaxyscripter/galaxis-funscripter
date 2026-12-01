//! Output devices: the simulated SR6 and the real one over USB serial.

use crate::sim::SimDevice;
use crate::tcode::{self, Axis};
use std::io::{self, Read, Write};
use std::path::Path;
use std::time::{Duration, Instant};

/// Something that accepts TCode lines.
pub trait Device: Send {
    /// Sends one line (ending in `\n`). An error means the device is gone.
    fn write_line(&mut self, line: &str) -> io::Result<()>;
    /// Cheap check that the device is still there (e.g. the USB port still exists).
    fn alive(&mut self) -> bool {
        true
    }
    fn label(&self) -> String;
}

/// What the device said about itself during the handshake.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct DeviceInfo {
    /// D0: name / firmware.
    pub name: String,
    /// D1: TCode version.
    pub tcode: String,
    /// D2: the axes it has.
    pub axes: Vec<Axis>,
    /// Raw handshake replies, for the log and the Device panel.
    pub raw: Vec<String>,
}

/// The six SR6 motion axes, used when the device doesn't list its axes.
pub const SR6_AXES: [Axis; 6] = [
    Axis::Stroke,
    Axis::Surge,
    Axis::Sway,
    Axis::Twist,
    Axis::Roll,
    Axis::Pitch,
];

/// Axis codes found in a D2 reply. TCode firmwares answer with one line per channel,
/// e.g. `L0 Up 0 9999` or just `L0 L1 R0 …`.
pub fn parse_axes(d2: &[String]) -> Vec<Axis> {
    let mut axes = Vec::new();
    for line in d2 {
        for word in line.split(|c: char| c.is_whitespace() || c == ',' || c == ':') {
            let w = word.trim().to_ascii_uppercase();
            if let Some(a) = Axis::ALL.into_iter().find(|a| a.code() == w) {
                if !axes.contains(&a) {
                    axes.push(a);
                }
            }
        }
    }
    if axes.is_empty() {
        axes = SR6_AXES.to_vec();
    }
    axes.sort_by_key(|a| *a as usize);
    axes
}

// ---------------------------------------------------------------------------------------------
// Simulated device

pub struct SimOutput {
    sim: SimDevice,
    started: Instant,
}

impl SimOutput {
    pub fn open(log_path: Option<&Path>) -> io::Result<(SimOutput, DeviceInfo)> {
        let sim = SimDevice::open(log_path)?;
        let raw: Vec<String> = tcode::HANDSHAKE
            .iter()
            .filter_map(|r| sim.reply(r))
            .map(String::from)
            .collect();
        let info = DeviceInfo {
            name: raw.first().cloned().unwrap_or_default(),
            tcode: raw.get(1).cloned().unwrap_or_default(),
            axes: parse_axes(&raw[2..]),
            raw,
        };
        Ok((
            SimOutput {
                sim,
                started: Instant::now(),
            },
            info,
        ))
    }
}

impl Device for SimOutput {
    fn write_line(&mut self, line: &str) -> io::Result<()> {
        let t = self.started.elapsed().as_secs_f64() * 1000.0;
        self.sim.send(t, line)?;
        // Keep the log readable while running: flush about once a second.
        if self.sim.lines_sent() % 100 == 0 {
            self.sim.flush()?;
        }
        Ok(())
    }

    fn label(&self) -> String {
        "Simulated SR6".into()
    }
}

impl Drop for SimOutput {
    fn drop(&mut self) {
        let _ = self.sim.flush();
    }
}

// ---------------------------------------------------------------------------------------------
// USB serial (SR6)

#[derive(Debug, Clone, PartialEq)]
pub struct PortInfo {
    /// Path to open, e.g. `/dev/cu.usbserial-0001` or `COM3`.
    pub name: String,
    /// Human-readable description, e.g. "CP2102 USB to UART (Silicon Labs)".
    pub label: String,
    pub usb: bool,
}

pub fn list_ports() -> Vec<PortInfo> {
    let Ok(ports) = serialport::available_ports() else {
        return Vec::new();
    };
    let mut out: Vec<PortInfo> = ports
        .into_iter()
        // On Mac every port appears twice (tty.* and cu.*); cu.* is the one to open.
        .filter(|p| !p.port_name.starts_with("/dev/tty."))
        .filter(|p| !p.port_name.contains("Bluetooth") && !p.port_name.contains("debug-console"))
        .map(|p| match p.port_type {
            serialport::SerialPortType::UsbPort(u) => {
                let product = u.product.unwrap_or_else(|| "USB serial".into());
                let maker = u
                    .manufacturer
                    .map(|m| format!(" ({m})"))
                    .unwrap_or_default();
                PortInfo {
                    label: format!("{product}{maker}"),
                    name: p.port_name,
                    usb: true,
                }
            }
            _ => PortInfo {
                label: p.port_name.clone(),
                name: p.port_name,
                usb: false,
            },
        })
        .collect();
    // USB ports first: the SR6 is almost always one of them.
    out.sort_by_key(|p| (!p.usb, p.name.clone()));
    out
}

/// Everything sent to a device and everything it says back, for finding out what went wrong.
/// Starts anew with every connection; at `MOST` bytes it keeps the newest half or so.
pub struct Recorder {
    path: std::path::PathBuf,
    out: io::BufWriter<std::fs::File>,
    started: Instant,
    size: u64,
    most: u64,
    flushed: Instant,
}

const MOST: u64 = 30_000_000;

impl Recorder {
    pub fn open(path: &Path) -> io::Result<Recorder> {
        if let Some(d) = path.parent() {
            std::fs::create_dir_all(d)?;
        }
        let now = Instant::now();
        Ok(Recorder {
            path: path.to_path_buf(),
            out: io::BufWriter::with_capacity(1 << 16, std::fs::File::create(path)?),
            started: now,
            size: 0,
            most: MOST,
            flushed: now,
        })
    }

    /// `>` sent (and how long sending took), `<` said by the device, `!` gone wrong. A recording
    /// that can't be written never gets in the way of the device.
    fn note(&mut self, what: char, took: Duration, text: &str) {
        let t = self.started.elapsed().as_secs_f64() * 1000.0;
        let s = format!(
            "{t:.1} {what} {:.2} {}\n",
            took.as_secs_f64() * 1000.0,
            text.trim_end().escape_debug()
        );
        let _ = self.out.write_all(s.as_bytes());
        self.size += s.len() as u64;
        if what != '>' || self.flushed.elapsed().as_millis() > 1000 {
            let _ = self.out.flush();
            self.flushed = Instant::now();
        }
        if self.size > self.most / 2 {
            let _ = self.out.flush();
            let _ = std::fs::rename(&self.path, self.path.with_extension("old.log"));
            if let Ok(f) = std::fs::File::create(&self.path) {
                self.out = io::BufWriter::with_capacity(1 << 16, f);
            }
            self.size = 0;
        }
    }
}

pub struct SerialDevice {
    port: Box<dyn serialport::SerialPort>,
    name: String,
    record: Option<Recorder>,
}

pub const BAUD: u32 = 115_200;

impl SerialDevice {
    /// Opens the port and runs the D0/D1/D2 handshake.
    /// Opening resets the SR6's ESP32, so this waits for it to finish booting first.
    pub fn connect(name: &str) -> Result<(SerialDevice, DeviceInfo), String> {
        let mut port = serialport::new(name, BAUD)
            .timeout(Duration::from_millis(50))
            .open()
            .map_err(|e| format!("couldn't open {name}: {e}"))?;
        // Boot messages: read until the port has been quiet for 400 ms (max 3 s).
        drain_until_quiet(
            &mut *port,
            Duration::from_millis(400),
            Duration::from_secs(3),
        );
        let mut raw = Vec::new();
        let mut replies: Vec<Vec<String>> = Vec::new();
        for req in tcode::HANDSHAKE {
            port.write_all(req.as_bytes())
                .map_err(|e| format!("couldn't write to {name}: {e}"))?;
            let _ = port.flush();
            let lines = read_lines(
                &mut *port,
                Duration::from_millis(250),
                Duration::from_millis(1500),
            );
            raw.extend(lines.iter().map(|l| format!("{}: {l}", req.trim())));
            replies.push(lines);
        }
        if replies.iter().all(|r| r.is_empty()) {
            return Err(format!(
                "{name} didn't answer the TCode handshake. Check it's the SR6 and that no other app is using it."
            ));
        }
        let info = DeviceInfo {
            name: replies[0].join(" "),
            tcode: replies[1].join(" "),
            axes: parse_axes(&replies[2]),
            raw,
        };
        Ok((
            SerialDevice {
                port,
                name: name.to_string(),
                record: None,
            },
            info,
        ))
    }
}

impl SerialDevice {
    /// Records what goes back and forth from now on.
    pub fn record(&mut self, path: &Path, info: &DeviceInfo) {
        self.record = Recorder::open(path).ok();
        if let Some(r) = self.record.as_mut() {
            for l in &info.raw {
                r.note('<', Duration::ZERO, l);
            }
        }
    }
}

impl Device for SerialDevice {
    fn write_line(&mut self, line: &str) -> io::Result<()> {
        let from = Instant::now();
        let sent = self.port.write_all(line.as_bytes());
        let took = from.elapsed();
        if let Some(r) = self.record.as_mut() {
            match &sent {
                Ok(()) => r.note('>', took, line),
                Err(e) => r.note('!', took, &format!("{e}: {line}")),
            }
        }
        sent?;
        // Discard anything the device sends back so its buffer never fills.
        let n = self.port.bytes_to_read().unwrap_or(0);
        if n > 0 {
            let mut sink = vec![0u8; n as usize];
            if let (Ok(n), Some(r)) = (self.port.read(&mut sink), self.record.as_mut()) {
                r.note('<', Duration::ZERO, &String::from_utf8_lossy(&sink[..n]));
            }
        }
        Ok(())
    }

    fn alive(&mut self) -> bool {
        // When the USB cable is pulled, the port's device file disappears (Mac/Linux).
        if self.name.starts_with("/dev/") {
            return Path::new(&self.name).exists();
        }
        self.port.bytes_to_read().is_ok()
    }

    fn label(&self) -> String {
        self.name.clone()
    }
}

fn drain_until_quiet(port: &mut dyn serialport::SerialPort, quiet: Duration, max: Duration) {
    let start = Instant::now();
    let mut last_data = Instant::now();
    let mut buf = [0u8; 256];
    while start.elapsed() < max && last_data.elapsed() < quiet {
        match port.read(&mut buf) {
            Ok(n) if n > 0 => last_data = Instant::now(),
            _ => {}
        }
    }
}

/// Reads lines until none arrive for `quiet` (or `max` passes).
fn read_lines(
    port: &mut dyn serialport::SerialPort,
    quiet: Duration,
    max: Duration,
) -> Vec<String> {
    let start = Instant::now();
    let mut last_data: Option<Instant> = None;
    let mut bytes = Vec::new();
    let mut buf = [0u8; 256];
    while start.elapsed() < max {
        if let Some(t) = last_data {
            if t.elapsed() > quiet {
                break;
            }
        }
        match port.read(&mut buf) {
            Ok(n) if n > 0 => {
                bytes.extend_from_slice(&buf[..n]);
                last_data = Some(Instant::now());
            }
            _ => {}
        }
    }
    String::from_utf8_lossy(&bytes)
        .lines()
        .map(|l| l.trim().to_string())
        .filter(|l| !l.is_empty())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn records_both_ways_and_stays_small() {
        let dir = std::env::temp_dir().join(format!("galaxy-rec-{}", std::process::id()));
        let path = dir.join("sr6.log");
        let mut r = Recorder::open(&path).unwrap();
        r.note('>', Duration::from_micros(250), "L05000I10 R05000I10\n");
        r.note('<', Duration::ZERO, "rst:0xf\r\nboot\n");
        let t = std::fs::read_to_string(&path).unwrap();
        assert!(t.contains("> 0.25 L05000I10 R05000I10\n"), "{t}");
        assert!(t.contains("< 0.00 rst:0xf\\r\\nboot\n"), "{t}");
        r.most = 4000;
        for _ in 0..1000 {
            r.note('<', Duration::ZERO, "L05000I10");
        }
        for f in [path.clone(), path.with_extension("old.log")] {
            assert!(std::fs::metadata(f).unwrap().len() < 2100);
        }
        drop(r);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn parses_axes_from_d2_replies() {
        let lines = vec![
            "L0 Up 0 9999".to_string(),
            "R0 Twist".into(),
            "R2 Pitch".into(),
            "V0 Vibe".into(),
        ];
        assert_eq!(
            parse_axes(&lines),
            vec![Axis::Stroke, Axis::Twist, Axis::Pitch, Axis::Vibe]
        );
        assert_eq!(
            parse_axes(&["L0 L1 L2 R0 R1 R2".to_string()]),
            SR6_AXES.to_vec()
        );
    }

    #[test]
    fn unreadable_d2_assumes_sr6() {
        assert_eq!(parse_axes(&["hello".to_string()]), SR6_AXES.to_vec());
        assert_eq!(parse_axes(&[]), SR6_AXES.to_vec());
    }

    #[test]
    fn simulated_device_handshakes() {
        let (_d, info) = SimOutput::open(None).unwrap();
        assert!(info.tcode.contains("TCode"));
        assert!(info.axes.contains(&Axis::Pitch));
        assert!(info.axes.contains(&Axis::Suction));
    }
}
