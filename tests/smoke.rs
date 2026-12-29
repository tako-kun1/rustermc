//! End-to-end check: boots Paper through rustermc, runs the NMS probe plugin,
//! queries the server like a 1.20.4 server list, then stops it cleanly.
//!
//! cargo test --release --test smoke -- --ignored --nocapture

use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc;
use std::time::{Duration, Instant};

const PORT: u16 = 25599;
const PROTOCOL: u32 = 765; // Minecraft 1.20.4
const TIMEOUT: Duration = Duration::from_secs(180);

/// Kills the server if the test fails before stopping it.
struct Server(Child);

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn find_jars(dir: &Path, jars: &mut Vec<String>) {
    for entry in fs::read_dir(dir).into_iter().flatten().flatten() {
        let path = entry.path();
        if path.is_dir() {
            find_jars(&path, jars);
        } else if path.extension().is_some_and(|e| e == "jar") {
            jars.push(path.to_str().unwrap().replace('\\', "/"));
        }
    }
}

fn run_tool(name: &str, args: &[&str]) {
    let java_home = PathBuf::from(std::env::var_os("JAVA_HOME").expect("JAVA_HOME is not set"));
    let status = Command::new(java_home.join("bin").join(name)).args(args).status().unwrap();
    assert!(status.success(), "{name} failed");
}

fn build_probe(root: &Path, server: &Path) {
    let probe = root.join("tests/nms-probe");
    let build = root.join("target/nms-probe");
    let classes = build.join("classes");
    let _ = fs::remove_dir_all(&classes);
    fs::create_dir_all(&classes).unwrap();

    let mut jars = Vec::new();
    find_jars(&server.join("libraries"), &mut jars);
    find_jars(&server.join("versions"), &mut jars);
    assert!(
        !jars.is_empty(),
        "Paper is not unpacked: run `rustermc --server-dir target/smoke-server` once"
    );
    // An argument file avoids the Windows command-line length limit.
    let separator = if cfg!(windows) { ";" } else { ":" };
    let arg_file = build.join("args");
    fs::write(&arg_file, format!("-cp \"{}\"", jars.join(separator))).unwrap();

    let classes = classes.to_str().unwrap();
    run_tool(
        "javac",
        &[
            "--release", "17", "-nowarn", "-d", classes,
            &format!("@{}", arg_file.display()),
            probe.join("src/probe/NmsProbe.java").to_str().unwrap(),
        ],
    );
    let plugins = server.join("plugins");
    fs::create_dir_all(&plugins).unwrap();
    run_tool(
        "jar",
        &[
            "cf", plugins.join("NmsProbe.jar").to_str().unwrap(),
            "-C", classes, ".",
            "-C", probe.to_str().unwrap(), "plugin.yml",
        ],
    );
}

fn varint(mut n: u32) -> Vec<u8> {
    let mut out = Vec::new();
    loop {
        let low = (n & 0x7f) as u8;
        n >>= 7;
        out.push(if n == 0 { low } else { low | 0x80 });
        if n == 0 {
            return out;
        }
    }
}

fn read_varint(stream: &mut impl Read) -> u32 {
    let mut value = 0;
    for shift in (0..35).step_by(7) {
        let mut byte = [0];
        stream.read_exact(&mut byte).unwrap();
        value |= u32::from(byte[0] & 0x7f) << shift;
        if byte[0] & 0x80 == 0 {
            return value;
        }
    }
    panic!("varint is too long");
}

fn query_status() -> String {
    let mut stream = TcpStream::connect(("127.0.0.1", PORT)).unwrap();
    stream.set_read_timeout(Some(Duration::from_secs(10))).unwrap();
    let host = b"127.0.0.1";
    let mut handshake = vec![0];
    handshake.extend(varint(PROTOCOL));
    handshake.extend(varint(host.len() as u32));
    handshake.extend(host);
    handshake.extend(PORT.to_be_bytes());
    handshake.push(1); // next state: status

    let mut request = varint(handshake.len() as u32);
    request.extend(handshake);
    request.extend([1, 0]); // empty status request
    stream.write_all(&request).unwrap();

    read_varint(&mut stream); // packet length
    assert_eq!(read_varint(&mut stream), 0, "unexpected packet id");
    let mut json = vec![0; read_varint(&mut stream) as usize];
    stream.read_exact(&mut json).unwrap();
    String::from_utf8(json).unwrap()
}

#[test]
#[ignore = "boots a real server; needs an accepted EULA in target/smoke-server"]
fn paper_boots_with_nms_plugin() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let server_dir = root.join("target/smoke-server");
    let eula = fs::read_to_string(server_dir.join("eula.txt")).unwrap_or_default();
    assert!(
        eula.contains("eula=true"),
        "read https://aka.ms/MinecraftEULA and, if you agree, set eula=true in target/smoke-server/eula.txt"
    );
    build_probe(root, &server_dir);

    let start = Instant::now();
    let mut child = Command::new(env!("CARGO_BIN_EXE_rustermc"))
        .arg("--server-dir")
        .arg(&server_dir)
        .args(["--jvm-arg", "-Xmx2G", "--", "--nogui", "--host", "127.0.0.1"])
        .args(["--port", &PORT.to_string()])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut stdin = child.stdin.take().unwrap();
    let stdout = child.stdout.take().unwrap();
    let mut server = Server(child);

    let (sender, lines) = mpsc::channel();
    let reader = std::thread::spawn(move || {
        for line in BufReader::new(stdout).split(b'\n').map_while(Result::ok) {
            let line = String::from_utf8_lossy(&line).trim_end().to_string();
            println!("{line}");
            let _ = sender.send(line);
        }
    });

    let (mut ready, mut probed) = (false, false);
    while !(ready && probed) {
        let line = lines
            .recv_timeout(TIMEOUT.saturating_sub(start.elapsed()))
            .expect("server exited or timed out before it was ready");
        assert!(!line.contains("NMS_PROBE FAIL"), "{line}");
        ready |= line.contains("Done (");
        probed |= line.contains("NMS_PROBE PASS");
    }

    let status = query_status();
    println!("STATUS {status}");
    assert!(status.contains(&format!("\"protocol\":{PROTOCOL}")), "{status}");

    stdin.write_all(b"stop\n").unwrap();
    let stopping = Instant::now();
    let exit = loop {
        if let Some(exit) = server.0.try_wait().unwrap() {
            break exit;
        }
        assert!(stopping.elapsed() < Duration::from_secs(30), "server did not stop");
        std::thread::sleep(Duration::from_millis(100));
    };
    reader.join().unwrap();
    assert!(exit.success(), "{exit}");
    println!("server ran for {:.0?}", start.elapsed());
}
