//! Protocol 1. A single in-flight request owns both scratch files until done.
//! Rust uses safe file I/O and Python maps those same private files.
use super::{Control, ExternalLaunch, Leg, Medium, Registration, Report, Settings, Spec};
use hf_raytracers::{BatchResources, Geo, Mode, Stop, Vec3, EARTH};
use serde_json::{json, Value};
use std::{
    fs::File,
    io::{self, BufRead, BufReader, Read, Seek, Write},
    process::{Child, Command, Stdio},
    sync::{mpsc, Arc, Mutex},
    time::{Duration, Instant},
};
type Result<T> = std::result::Result<T, String>;
const MAX_CONTROL: usize = 65536;

struct JobDir(std::path::PathBuf);
impl JobDir {
    fn new() -> io::Result<Self> {
        let path = std::env::temp_dir().join(crate::antenna::store::new_id("pytrazers"));
        let mut builder = std::fs::DirBuilder::new();
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt;
            builder.mode(0o700);
        }
        builder.create(&path)?;
        Ok(Self(path))
    }
    fn path(&self) -> &std::path::Path {
        &self.0
    }
}
impl Drop for JobDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}
pub(super) struct Worker {
    child: Child,
    replies: mpsc::Receiver<Result<Value>>,
    logs: Arc<Mutex<String>>,
    io: File,
    scratch: File,
    capacity: usize,
    _dir: JobDir,
}
fn file(dir: &JobDir, name: &str, size: usize) -> io::Result<File> {
    let f = File::options()
        .read(true)
        .write(true)
        .create_new(true)
        .open(dir.path().join(name))?;
    f.set_len(size as u64)?;
    Ok(f)
}
fn decode(frame: &[u8]) -> Result<Value> {
    if frame.len() > MAX_CONTROL {
        return Err("Oversized Python control message.".into());
    }
    serde_json::from_slice(frame).map_err(|e| format!("Invalid pytrazers protocol frame. {e}"))
}
impl Worker {
    pub fn open(r: &Registration, ctl: &Control) -> Result<(Self, Report)> {
        r.validate()?;
        let dir = JobDir::new().map_err(|e| e.to_string())?;
        let capacity =
            (BatchResources::current().working_bytes / 16).clamp(1024 * 1024, 128 * 1024 * 1024);
        let io = file(&dir, "legs.bin", capacity).map_err(|e| e.to_string())?;
        let scratch = file(&dir, "queries.bin", capacity).map_err(|e| e.to_string())?;
        let mut cmd = Command::new(&r.python);
        cmd.current_dir(dir.path())
            .args(["-u", "-m", "pytrazers.worker", "--", &r.source, &r.factory])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        #[cfg(unix)]
        {
            use std::os::unix::process::CommandExt;
            cmd.process_group(0);
        }
        let mut child = cmd
            .spawn()
            .map_err(|e| format!("Cannot launch {}. {e}", r.python))?;
        let stdout = child.stdout.take().unwrap();
        let mut stderr = child.stderr.take().unwrap();
        let logs = Arc::new(Mutex::new(String::new()));
        let tail = logs.clone();
        std::thread::spawn(move || {
            let mut buf = [0; 2048];
            while let Ok(n) = stderr.read(&mut buf) {
                if n == 0 {
                    break;
                }
                let mut s = tail.lock().unwrap();
                if s.len() > 4096 {
                    s.clear();
                }
                s.push_str(&String::from_utf8_lossy(&buf[..n]));
            }
        });
        let (tx, replies) = mpsc::sync_channel(2);
        std::thread::spawn(move || {
            let mut input = BufReader::new(stdout);
            loop {
                let mut line = Vec::new();
                match (&mut input)
                    .take(MAX_CONTROL as u64 + 1)
                    .read_until(b'\n', &mut line)
                {
                    Ok(0) | Err(_) => break,
                    _ => {
                        if tx.send(decode(&line)).is_err() {
                            break;
                        }
                    }
                }
            }
        });
        let w = Self {
            child,
            replies,
            logs,
            io,
            scratch,
            capacity,
            _dir: dir,
        };
        let hello = w.recv(ctl, true).map_err(|e| {
            format!(
                "{e}\nCheck the selected environment with \"{}\" -m pip show pytrazers",
                r.python
            )
        })?;
        if hello["op"] != "hello" || hello["protocol"] != 1 {
            return Err("Unsupported pytrazers protocol.".into());
        }
        let spec: Spec = serde_json::from_value(hello["spec"].clone())
            .map_err(|e| format!("Invalid solver specification. {e}"))?;
        let split = spec.modes == ["O", "X"] || spec.modes == ["X", "O"];
        if (!split && spec.modes != ["scalar"])
            || spec.id.trim().is_empty()
            || spec.name.trim().is_empty()
            || spec.geometries.is_empty()
            || spec
                .geometries
                .iter()
                .any(|g| !matches!(g.as_str(), "section" | "sweep" | "volume"))
            || spec.backends.is_empty()
            || spec
                .backends
                .iter()
                .any(|b| !matches!(b.as_str(), "cpu" | "gpu"))
        {
            return Err(
                "Invalid solver ID, geometry, backend or mode set. Use scalar or O and X together."
                    .into(),
            );
        }
        let text = |k: &str| hello[k].as_str().unwrap_or_default().to_owned();
        let report = Report {
            key: r.key,
            split,
            spec,
            python: text("python"),
            sdk: text("sdk"),
            revision: text("revision"),
            ..Default::default()
        };
        Ok((w, report))
    }

    fn send(&mut self, v: Value) -> Result<()> {
        let mut b = v.to_string().into_bytes();
        b.push(b'\n');
        self.child
            .stdin
            .as_mut()
            .ok_or("Python worker stopped.")?
            .write_all(&b)
            .map_err(|e| e.to_string())
    }
    fn recv(&self, ctl: &Control, startup: bool) -> Result<Value> {
        let start = Instant::now();
        loop {
            if ctl.cancelled() {
                return Err("Python raytrace cancelled.".into());
            }
            if startup && start.elapsed() > Duration::from_secs(45) {
                return Err("Python worker startup timed out.".into());
            }
            match self.replies.recv_timeout(Duration::from_millis(50)) {
                Ok(reply) => {
                    let v = reply?;
                    return if v["op"] == "error" {
                        Err(format!(
                            "Python solver failed. {}",
                            v["message"].as_str().unwrap_or_default()
                        ))
                    } else {
                        Ok(v)
                    };
                }
                Err(mpsc::RecvTimeoutError::Timeout) => continue,
                Err(_) => {
                    return Err(format!(
                        "Python worker exited. {}",
                        self.logs.lock().unwrap().trim()
                    ))
                }
            }
        }
    }
    pub fn rows(&self) -> usize {
        self.capacity / (128 + 24 * 1024)
    }
    pub fn prepare(
        &mut self,
        air: &super::super::medium::Atmosphere,
        ctl: &Control,
        geometry: &str,
        backend: &str,
        epoch: i64,
        max_hops: usize,
    ) -> Result<()> {
        self.send(
            json!({"op":"prepare","protocol":1,"geometry":geometry,"backend":backend,
            "epoch":epoch,"max_hops":max_hops,"top_km":air.top_km(),"model":air.provenance(),
            "threads":BatchResources::current().workers,"buffer_bytes":self.capacity}),
        )?;
        let reply = self.receive_result(air, ctl, true)?;
        if reply["op"] != "ready" {
            return Err("Expected ready from pytrazers.".into());
        }
        Ok(())
    }
    fn receive_result(&mut self, env: &dyn Medium, ctl: &Control, startup: bool) -> Result<Value> {
        loop {
            let frame = self.recv(ctl, startup)?;
            if frame["op"] != "sample" {
                return Ok(frame);
            }
            let n = frame["count"]
                .as_u64()
                .filter(|&n| n > 0 && n <= self.capacity as u64 / 24)
                .ok_or("Invalid field query size.")? as usize;
            let kind = frame["kind"].as_str().ok_or("Missing field name.")?;
            let mut b = read_bytes(&mut self.scratch, n * 24)?;
            let mut points = Vec::with_capacity(n);
            let mut data = &b[..];
            for _ in 0..n {
                let p = vector(&mut data)?;
                if kind == "ground" {
                    if p.0.abs() > 90. || p.1.abs() > 360. {
                        return Err("Invalid soil coordinates.".into());
                    }
                } else if p.norm() < 1. || p.norm() > 1e6 {
                    return Err("Invalid ECEF position.".into());
                }
                points.push(p);
            }
            b.clear();
            let mut values = vec![0.; n];
            if kind == "ne" {
                env.ne_batch(&points, &mut values);
            }
            for (p, v) in points.into_iter().zip(values) {
                let a = match kind {
                    "ne" => Vec3(v, 0., 0.),
                    "field" => env.field(p),
                    "ground" => {
                        let (soil, source) = env.ground_sample(Geo::new(p.0, p.1));
                        let index = match source {
                            "Average land" => 0.,
                            "Sea water" => 1.,
                            // Both variants use SoilGrids conductivity.
                            crate::predict::Ground::SOILGRIDS | crate::predict::Ground::COMBINED => 3.,
                            _ => 4.,
                        };
                        Vec3(soil.epsilon, soil.sigma, index)
                    }
                    _ => return Err("Unknown Python field query.".into()),
                };
                put(&mut b, a);
            }
            write_bytes(&mut self.scratch, &b)?;
            self.send(json!({"op":"sampled","count":n}))?;
        }
    }

    pub fn trace(
        &mut self,
        env: &dyn Medium,
        s: &Settings,
        shots: &[ExternalLaunch],
        ctl: &Control,
    ) -> Result<(Vec<Leg>, String, f64)> {
        let mut b = Vec::with_capacity(56 * shots.len());
        for l in shots {
            put(&mut b, l.start);
            put(&mut b, l.direction);
            let mode: u32 = match l.mode {
                Mode::Scalar => 0,
                Mode::O => 1,
                Mode::X => 2,
            };
            b.extend(mode.to_le_bytes());
            b.extend((l.hop as u32).to_le_bytes());
        }
        write_bytes(&mut self.io, &b)?;
        self.send(json!({"op":"trace","count":shots.len(),"mhz":s.mhz,"step_km":s.step_km,"tolerance":s.tolerance,"paths":s.paths}))?;
        let done = self.receive_result(env, ctl, false)?;
        if done["op"] != "done" {
            return Err("Invalid Python trace response.".into());
        }
        let backend = done["backend"]
            .as_str()
            .ok_or("Missing Python backend.")?
            .to_owned();
        let ms = done["compute_s"]
            .as_f64()
            .filter(|s| *s >= 0. && *s < 1e10)
            .ok_or("Invalid Python duration.")?
            * 1000.;
        let size = done["size"]
            .as_u64()
            .filter(|&n| n <= self.capacity as u64)
            .ok_or("Invalid Python result size.")? as usize;
        let data = read_bytes(&mut self.io, size)?;
        Ok((parse(&data, shots, s.paths)?, backend, ms))
    }

    pub fn stop(&mut self) {
        if self.child.try_wait().ok().flatten().is_none() {
            #[cfg(unix)]
            let _ = Command::new("/bin/kill")
                .args(["-KILL", "--", &format!("-{}", self.child.id())])
                .status();
            #[cfg(windows)]
            let _ = Command::new("taskkill")
                .args(["/T", "/F", "/PID", &self.child.id().to_string()])
                .status();
            let _ = self.child.kill();
        }
        let _ = self.child.wait();
    }
}
impl Drop for Worker {
    fn drop(&mut self) {
        if self.child.try_wait().ok().flatten().is_none() {
            let _ = self.send(json!({"op":"close"}));
            self.child.stdin.take();
            for _ in 0..20 {
                if self.child.try_wait().ok().flatten().is_some() {
                    return;
                }
                std::thread::sleep(Duration::from_millis(10));
            }
            self.stop();
        }
    }
}

fn read_bytes(file: &mut File, n: usize) -> Result<Vec<u8>> {
    let mut b = vec![0; n];
    file.rewind()
        .and_then(|_| file.read_exact(&mut b))
        .map_err(|e| e.to_string())?;
    Ok(b)
}
fn write_bytes(file: &mut File, bytes: &[u8]) -> Result<()> {
    file.rewind()
        .and_then(|_| file.write_all(bytes))
        .map_err(|e| e.to_string())
}
fn put(b: &mut Vec<u8>, v: Vec3) {
    for d in [v.0, v.1, v.2] {
        b.extend(d.to_le_bytes());
    }
}
fn take<const N: usize>(data: &mut &[u8]) -> Result<[u8; N]> {
    let (a, b) = data
        .split_at_checked(N)
        .ok_or("Truncated Python ray data.")?;
    *data = b;
    Ok(a.try_into().unwrap())
}
fn double(b: &mut &[u8]) -> Result<f64> {
    let x = f64::from_le_bytes(take(b)?);
    if !x.is_finite() {
        return Err("Non-finite Python ray data.".into());
    }
    Ok(x)
}
fn vector(b: &mut &[u8]) -> Result<Vec3> {
    Ok(Vec3(double(b)?, double(b)?, double(b)?))
}
fn parse(mut b: &[u8], shots: &[ExternalLaunch], paths: bool) -> Result<Vec<Leg>> {
    let mut legs = Vec::with_capacity(shots.len());
    for shot in shots {
        let stop = match u32::from_le_bytes(take(&mut b)?) {
            0 => Stop::Ground,
            1 => Stop::Escape,
            2 => Stop::Limit,
            3 => Stop::Missing,
            4 => Stop::Numerical,
            5 => Stop::Unsupported,
            _ => return Err("Unknown Python stop code.".into()),
        };
        let n = u32::from_le_bytes(take(&mut b)?) as usize;
        if n > b.len() / 24 {
            return Err("Invalid Python path length.".into());
        }
        let end = vector(&mut b)?;
        let direction = vector(&mut b)?;
        let mut leg = Leg::external(stop, end, direction, vec![]);
        leg.apex = vector(&mut b)?;
        leg.range_km = double(&mut b)?;
        leg.length_km = double(&mut b)?;
        leg.group_km = double(&mut b)?;
        leg.phase_km = double(&mut b)?;
        let absorption = double(&mut b)?;
        let spreading = double(&mut b)?;
        if absorption != -1. {
            leg.absorption_db = Some(absorption)
        }
        if spreading != -1. {
            leg.spreading_km = Some(spreading)
        }
        if leg.absorption_db.is_some_and(|a| a < 0.)
            || leg.spreading_km.is_some_and(|d| d <= 0.)
            || !(1.0..1e6).contains(&end.norm())
            || !(1.0..1e6).contains(&leg.apex.norm())
            || (direction.norm() - 1.).abs() > 1e-5
            || leg.range_km < 0.
            || leg.length_km < 0.
            || (stop == Stop::Ground
                && ((end.norm() - EARTH).abs() > 0.01
                    || direction.dot(end) > 1e-5
                    || leg.length_km <= 0.
                    || leg.group_km <= 0.
                    || leg.phase_km <= 0.
                    || (paths && n == 0)))
        {
            return Err(
                "Invalid Python leg. Check ECEF km, forward unit direction, path and distances."
                    .into(),
            );
        }
        leg.steps = n;
        if paths {
            leg.path.push(shot.start);
        }
        for _ in 0..n {
            let p = vector(&mut b)?;
            if !(1.0..1e6).contains(&p.norm()) {
                return Err("Invalid Python path vertex.".into());
            }
            if paths {
                leg.path.push(p);
            }
        }
        if paths && leg.path.last() != Some(&end) {
            leg.path.push(end);
        }
        legs.push(leg);
    }
    if !b.is_empty() {
        return Err("Unexpected trailing Python ray data.".into());
    }
    Ok(legs)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn launch() -> ExternalLaunch {
        ExternalLaunch {
            start: Vec3(EARTH, 0., 0.),
            direction: Vec3(1., 0., 0.),
            mode: Mode::Scalar,
            hop: 1,
        }
    }
    #[test]
    fn reject_invalid_frames_and_ray_data() {
        assert!(decode(&vec![b' '; MAX_CONTROL + 1]).is_err());
        assert!(parse(&[], &[launch()], false).is_err());
        let mut b = vec![0u8; 128];
        b[4..8].copy_from_slice(&u32::MAX.to_le_bytes());
        assert!(parse(&b, &[launch()], false).is_err());
        b[4..8].fill(0);
        b[8..16].copy_from_slice(&f64::NAN.to_le_bytes());
        assert!(parse(&b, &[launch()], false).is_err());
    }
    #[test]
    #[ignore = "requires PYTRAZERS_PYTHON with both examples installed"]
    fn python_example_fans() {
        use super::super::super::{medium, Drivers, Env, Ground, Input, SoilSource};
        use crate::ionoconfig::{IonoConfig, ModelType};
        use hf_raytracers::Geometry;
        let time = chrono::DateTime::from_timestamp(1781976600, 0).unwrap();
        let ctl = Control::default().with_timeout(Duration::from_secs(90));
        let model = ModelType::NeQuick2;
        let input = Input::Config(IonoConfig {
            id: "test".into(),
            name: "test".into(),
            model,
            values: model.defaults(),
            saved_at: String::new(),
            sami3: None,
            capture: None,
            archive: None,
        });
        let air = medium::prepare_map(
            &input,
            &Drivers::quiet(time),
            &Env::embedded(time),
            Ground::test_land_sea(),
            SoilSource::LandSea,
            30,
            &ctl,
        )
        .unwrap();
        for (name, geometry) in [("snell", "sweep"), ("hamiltonian", "volume")] {
            let r = Registration {
                python: std::env::var("PYTRAZERS_PYTHON").unwrap(),
                source: format!("entry:{name}"),
                factory: "Solver".into(),
                ..Default::default()
            };
            let (mut w, _) = Worker::open(&r, &ctl).unwrap();
            w.prepare(&air, &ctl, geometry, "cpu", time.timestamp(), 1)
                .unwrap();
            let s = Settings {
                geometry: if name == "snell" {
                    Geometry::Sweep
                } else {
                    Geometry::Volume
                },
                mhz: 7.,
                paths: true,
                ..Settings::default()
            };
            let site = Geo::new(40., -75.);
            let rays: Vec<_> = [10., 20., 30., 40.]
                .into_iter()
                .map(|a| ExternalLaunch {
                    start: site.ecef(0.),
                    direction: site.direction(250., a),
                    ..launch()
                })
                .collect();
            let (legs, backend, _) = w.trace(&air, &s, &rays, &ctl).unwrap();
            assert_eq!(backend, "cpu");
            let stops: Vec<_> = legs.iter().map(|l| l.stop).collect();
            eprintln!("{name} {stops:?}");
            assert!(stops.contains(&Stop::Ground));
        }
    }
    #[test]
    #[ignore = "requires PYTRAZERS_PYTHON"]
    fn python_cancel_hung_worker() {
        let dir = JobDir::new().unwrap();
        let source = dir.path().join("stuck.py");
        std::fs::write(&source, "import time\ntime.sleep(600)\n").unwrap();
        let r = Registration {
            python: std::env::var("PYTRAZERS_PYTHON").unwrap(),
            source: source.display().to_string(),
            factory: "Solver".into(),
            ..Default::default()
        };
        let start = Instant::now();
        let ctl = Control::default().with_timeout(Duration::from_millis(400));
        let err = Worker::open(&r, &ctl).err().unwrap();
        assert!(err.contains("cancelled"), "{err}");
        assert!(start.elapsed() < Duration::from_secs(8));
    }
}
