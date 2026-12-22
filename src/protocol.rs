//! Single-phase Deye, Solarman V5 over TCP. Only two fixed FC03 requests.
//! Use from the polling worker. A failed poll discards its stream and all partial results.
use crate::model::{Connection, Reading};
use std::{
    io::{self, Read, Write},
    net::{SocketAddr, TcpStream},
    time::{Duration, Instant},
};

#[derive(Default)]
pub struct Logger {
    sequence: u8,
}

#[derive(Clone, Copy)]
enum Block {
    Live,
    Frequency,
}

impl Block {
    fn address_count(self) -> (u16, u16) {
        match self {
            Self::Live => (150, 42),
            // Two words distinguish this reply from the one-word FC03 replies
            // of PhoneBox even if both 8-bit sequences happen to coincide.
            Self::Frequency => (79, 2),
        }
    }
}

fn crc(data: &[u8]) -> u16 {
    let mut value = 0xffffu16;
    for &b in data {
        value ^= u16::from(b);
        for _ in 0..8 {
            value = (value >> 1) ^ if value & 1 == 1 { 0xa001 } else { 0 };
        }
    }
    value
}

fn sum(data: &[u8]) -> u8 {
    data.iter().copied().fold(0, u8::wrapping_add)
}

fn request(c: &Connection, seq: u8, block: Block) -> [u8; 36] {
    let mut b = [0; 36];
    b[..6].copy_from_slice(&[0xa5, 23, 0, 0x10, 0x45, seq]);
    b[7..11].copy_from_slice(&c.serial.to_le_bytes());
    b[11] = 2;
    let (start, count) = block.address_count();
    b[26] = c.slave;
    b[27] = 3;
    b[28..30].copy_from_slice(&start.to_be_bytes());
    b[30..32].copy_from_slice(&count.to_be_bytes());
    let check = crc(&b[26..32]);
    b[32..34].copy_from_slice(&check.to_le_bytes());
    b[34] = sum(&b[1..34]);
    b[35] = 0x15;
    b
}

fn decode(b: &[u8], c: &Connection, seq: u8, block: Block) -> Result<Option<Vec<u16>>, String> {
    let n = b.len();
    if n < 14
        || b[0] != 0xa5
        || b[n - 1] != 0x15
        || usize::from(u16::from_le_bytes([b[1], b[2]])) + 13 != n
    {
        return Err("Solarman V5: frame length / marker".into());
    }
    if sum(&b[1..n - 2]) != b[n - 2] {
        return Err("Solarman V5: checksum".into());
    }
    if b[7..11] != c.serial.to_le_bytes() {
        return Err("Solarman V5: logger SN".into());
    }
    // Other clients may receive copies of each other's replies.
    if b[3..5] == [0x10, 0x47] || b[5] != seq {
        return Ok(None);
    }
    if n < 32 || b[3..5] != [0x10, 0x15] || b[11] != 2 {
        return Err("Solarman V5: response type".into());
    }
    let mut rtu = &b[25..n - 2];
    let size = 2 * usize::from(block.address_count().1);
    // Some logger firmware appends an extra zero CRC. Keep the original CRC mandatory.
    if rtu.len() == size + 7 && rtu.ends_with(&[0, 0]) {
        rtu = &rtu[..size + 5];
    }
    if crc(rtu) != 0 || rtu[0] != c.slave {
        return Err("Modbus: CRC / ID".into());
    }
    if rtu[1] == 0x83 {
        return Err(format!("Modbus: exception 0x{:02X}", rtu[2]));
    }
    if rtu[1] != 3
        || rtu.len() != usize::from(rtu[2]) + 5
        || rtu[2] == 0
        || !rtu[2].is_multiple_of(2)
    {
        return Err("Modbus: FC03 / byte count".into());
    }
    if usize::from(rtu[2]) != size {
        return Ok(None);
    }
    Ok(Some(
        rtu[3..size + 3]
            .as_chunks::<2>()
            .0
            .iter()
            .copied()
            .map(u16::from_be_bytes)
            .collect(),
    ))
}

fn read_until(mut socket: &TcpStream, mut buf: &mut [u8], end: Instant) -> io::Result<()> {
    while !buf.is_empty() {
        let remaining = end.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            return Err(io::ErrorKind::TimedOut.into());
        }
        socket.set_read_timeout(Some(remaining))?;
        let n = socket.read(buf)?;
        if n == 0 {
            return Err(io::ErrorKind::UnexpectedEof.into());
        }
        buf = &mut buf[n..];
    }
    Ok(())
}

fn rx_error(e: io::Error) -> String {
    if matches!(
        e.kind(),
        io::ErrorKind::TimedOut | io::ErrorKind::WouldBlock
    ) || e.raw_os_error() == Some(10060)
    {
        return "TCP RX timeout".into();
    }
    format!("TCP RX: {e}")
}

pub fn timed_out(error: &str) -> bool {
    matches!(
        error,
        "FC03 @150: TCP RX timeout" | "FC03 @79: TCP RX timeout"
    )
}

fn exchange(
    mut socket: &TcpStream,
    c: &Connection,
    seq: u8,
    block: Block,
    timeout: Duration,
) -> Result<Vec<u16>, String> {
    let end = Instant::now() + timeout;
    socket
        .set_write_timeout(Some(timeout))
        .map_err(|e| e.to_string())?;
    socket
        .write_all(&request(c, seq, block))
        .map_err(|e| format!("TCP TX: {e}"))?;
    let mut buf = [0; 256];
    loop {
        read_until(socket, &mut buf[..3], end).map_err(rx_error)?;
        let n = 13 + usize::from(u16::from_le_bytes([buf[1], buf[2]]));
        if buf[0] != 0xa5 || n > buf.len() {
            return Err("Solarman V5: invalid header".into());
        }
        read_until(socket, &mut buf[3..n], end).map_err(rx_error)?;
        if let Some(values) = decode(&buf[..n], c, seq, block)? {
            return Ok(values);
        }
    }
}

impl Logger {
    pub fn read(&mut self, c: &Connection) -> Result<Reading, String> {
        let ip = c.ip.trim().parse().map_err(|_| "Invalid IP")?;
        let addr = SocketAddr::new(ip, c.port);
        if c.port == 0 || c.serial == 0 || !(1..=247).contains(&c.slave) {
            return Err("Invalid port, logger SN or Modbus ID".into());
        }
        let timeout = Duration::from_secs(c.timeout.clamp(1, 60));
        // V5 loggers can forward a different client's replies to an idle socket.
        // Keep one connection for the two reads, then release the slot between polls.
        let stream = TcpStream::connect_timeout(&addr, timeout).map_err(|e| format!("TCP: {e}"))?;
        let mut poll = |block: Block| {
            self.sequence = self.sequence.wrapping_add(1);
            exchange(&stream, c, self.sequence, block, timeout)
                .map_err(|e| format!("FC03 @{}: {e}", block.address_count().0))
        };
        let live = poll(Block::Live)?;
        let hz = poll(Block::Frequency)?;
        telemetry(&live, hz[0])
    }
}

fn telemetry(live: &[u16], frequency: u16) -> Result<Reading, String> {
    if live.len() != 42 {
        return Err("Incomplete data".into());
    }
    let reg = |addr: usize| live[addr - 150];
    let signed = |addr| f64::from(reg(addr) as i16);
    if reg(184) > 100 {
        return Err("Invalid SOC".into());
    }
    let grid_v = (reg(150) <= 5500).then(|| f64::from(reg(150)) / 10.0);
    let grid_hz = (frequency <= 10000).then(|| f64::from(frequency) / 100.0);
    let grid = grid_v.zip(grid_hz).map(|(v, hz)| v > 180. && hz > 45.);
    let pv = &live[36..40];
    Ok(Reading {
        soc: Some(f64::from(reg(184))),
        load: Some(signed(178)),
        temp: (reg(182) <= 3000).then(|| (f64::from(reg(182)) - 1000.) / 10.),
        voltage: (reg(183) != u16::MAX).then(|| f64::from(reg(183)) / 100.),
        battery: Some(signed(190)),
        current: Some(signed(191) / 100.),
        grid_v,
        grid_hz,
        grid,
        grid_w: Some(signed(169)),
        solar: (!pv.contains(&u16::MAX)).then(|| pv.iter().copied().map(f64::from).sum()),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn connection() -> Connection {
        Connection {
            serial: 0x01020304,
            slave: 1,
            timeout: 2,
            ..Connection::default()
        }
    }

    fn frame(seq: u8, data: &[u16]) -> Vec<u8> {
        let mut b = vec![0u8; 25];
        b[..7].copy_from_slice(&[0xa5, 19 + 2 * data.len() as u8, 0, 0x10, 0x15, seq, 1]);
        b[7..11].copy_from_slice(&connection().serial.to_le_bytes());
        b[11] = 2;
        b.extend([1, 3, 2 * data.len() as u8]);
        b.extend(data.iter().flat_map(|v| v.to_be_bytes()));
        b.extend(crc(&b[25..]).to_le_bytes());
        b.extend([sum(&b[1..]), 0x15]);
        b
    }

    #[test]
    fn exact_fc03_request_matches_reference_encoder() {
        // Synthetic logger SN, generated independently with PySolarmanV5 + umodbus.
        assert_eq!(
            request(&connection(), 1, Block::Live),
            [
                0xa5, 0x17, 0, 0x10, 0x45, 1, 0, 4, 3, 2, 1, 2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
                0, 0, 1, 3, 0, 0x96, 0, 0x2a, 0x24, 0x39, 0x9a, 0x15
            ]
        );
    }

    #[test]
    fn rejects_truncation_wrong_serial_and_bad_checksums() {
        let c = connection();
        let parse = |b: &[u8]| decode(b, &c, 255, Block::Frequency);
        let mut good = frame(255, &[4999, 200]);
        assert_eq!(parse(&good), Ok(Some(vec![4999, 200])));
        for len in 0..good.len() {
            assert!(parse(&good[..len]).is_err())
        }
        for index in [0, 1, 3, 7, 11, 25, 26, 27, 28, 32] {
            let mut b = good.clone();
            b[index] ^= 1;
            let end = b.len() - 2;
            b[end] = sum(&b[1..end]);
            assert!(parse(&b).is_err(), "{index}");
        }
        good[19] ^= 1;
        assert!(parse(&good).is_err());
    }

    #[test]
    fn ignores_other_clients() {
        let c = connection();
        for b in [
            frame(13, &[5010, 0]),
            frame(14, &[2221]),
            frame(14, &[0; 13]),
        ] {
            assert_eq!(decode(&b, &c, 14, Block::Frequency), Ok(None));
        }
    }

    #[test]
    fn signed_values_grid_limits_and_missing_data() {
        let mut live = [0; 42];
        live[0] = 2300;
        live[19] = (-234_i16) as u16;
        live[28] = 1200;
        live[32] = 971;
        live[33] = 5180;
        live[34] = 78;
        live[36..40].copy_from_slice(&[200, 0, 300, 400]);
        live[40] = (-2200_i16) as u16;
        live[41] = (-4250_i16) as u16;
        let x = telemetry(&live, 5000).unwrap();
        assert_eq!(x.soc, Some(78.));
        assert_eq!(x.load, Some(1200.));
        assert_eq!(x.temp, Some(-2.9));
        assert_eq!(x.voltage, Some(51.8));
        assert_eq!(x.grid_w, Some(-234.));
        assert_eq!(x.battery, Some(-2200.));
        assert_eq!(x.current, Some(-42.5));
        assert_eq!(x.solar, Some(900.));
        assert_eq!(x.grid, Some(true));
        assert_eq!(telemetry(&live, 4500).unwrap().grid, Some(false));
        live[0] = 1800;
        assert_eq!(telemetry(&live, 5000).unwrap().grid, Some(false));
        live[0] = u16::MAX;
        live[37] = u16::MAX;
        let missing = telemetry(&live, 5000).unwrap();
        assert_eq!(missing.grid, None);
        assert_eq!(missing.solar, None);
        live[34] = 101;
        assert!(telemetry(&live, 5000).is_err());
        assert!(telemetry(&[], 5000).is_err());
    }

    #[test]
    fn distinguishes_timeout_from_crc_or_disconnect() {
        assert_eq!(
            rx_error(io::Error::from_raw_os_error(10060)),
            "TCP RX timeout"
        );
        assert!(timed_out("FC03 @150: TCP RX timeout"));
        assert!(!timed_out("FC03 @150: CRC"));
        assert!(!timed_out(&rx_error(io::ErrorKind::UnexpectedEof.into())));
    }
    #[test]
    fn releases_logger_between_complete_polls() {
        let listener = std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let c = Connection {
            ip: "127.0.0.1".into(),
            port: listener.local_addr().unwrap().port(),
            ..connection()
        };
        let server = std::thread::spawn(move || {
            for soc in [63, 64] {
                let (mut socket, _) = listener.accept().unwrap();
                socket
                    .set_read_timeout(Some(Duration::from_secs(2)))
                    .unwrap();
                let mut packet = [0; 36];
                socket.read_exact(&mut packet).unwrap();
                let mut regs = [0; 42];
                regs[34] = soc;
                socket.write_all(&frame(packet[5], &regs)).unwrap();
                socket.read_exact(&mut packet).unwrap();
                socket.write_all(&frame(packet[5], &[5000, 0])).unwrap();
                assert_eq!(socket.read(&mut packet).unwrap(), 0);
            }
        });
        let mut logger = Logger::default();
        for soc in [63., 64.] {
            assert_eq!(logger.read(&c).unwrap().soc, Some(soc));
        }
        server.join().unwrap();
    }
    #[test]
    fn tcp_polls_survive_fragmentation_and_reconnect_after_disconnect() {
        use std::net::TcpListener;
        let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let c = Connection {
            ip: "127.0.0.1".into(),
            port: listener.local_addr().unwrap().port(),
            ..connection()
        };
        let server = std::thread::spawn(move || {
            for healthy in [false, true] {
                let (mut socket, _) = listener.accept().unwrap();
                socket
                    .set_read_timeout(Some(Duration::from_secs(2)))
                    .unwrap();
                let mut packet = [0; 36];
                socket.read_exact(&mut packet).unwrap();
                assert_eq!(&packet[27..32], &[3, 0, 150, 0, 42]);
                if healthy {
                    let mut regs = [0; 42];
                    regs[34] = 62;
                    regs[0] = 2200;
                    let data = frame(packet[5], &regs);
                    socket.write_all(&data[..1]).unwrap();
                    socket.write_all(&data[1..]).unwrap();
                    socket.read_exact(&mut packet).unwrap();
                    assert_eq!(&packet[27..32], &[3, 0, 79, 0, 2]);
                    // Foreign reply immediately followed by ours.
                    socket
                        .write_all(
                            &[frame(packet[5], &[2200]), frame(packet[5], &[5000, 0])].concat(),
                        )
                        .unwrap();
                }
            }
        });
        let mut log = Logger::default();
        assert!(log.read(&c).is_err());

        let data = log.read(&c).unwrap();
        assert_eq!(data.soc, Some(62.));
        assert_eq!(data.grid, Some(true));
        server.join().unwrap();
    }
}
