//! Protocols 1 and 2. A single in-flight request owns both scratch files until done.
//! Rust uses safe file I/O and Python maps those same private files.
use super::continuations::{reflected, Pending};
use super::{
    Control, ExternalLaunch, Leg, Medium, Performance, Registration, Report, Settings, Spec,
};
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
    stderr_done: mpsc::Receiver<()>,
    io: File,
    scratch: File,
    capacity: usize,
    protocol: u32,
    shared: Vec<String>,
    pub grids: Vec<String>,
    multi: bool,
    max_hops: usize,
    pending: Pending,
    host_ms: f64,
    last_backend: String,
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
impl Spec {
    fn check(&self) -> Result<bool> {
        for (field, value) in [("id", &self.id), ("name", &self.name)] {
            if value.trim().is_empty() {
                return Err(format!("SolverSpec.{field} must be a nonempty string."));
            }
        }
        for (field, values, allowed) in [
            (
                "geometries",
                &self.geometries,
                &["section", "sweep", "volume"][..],
            ),
            ("backends", &self.backends, &["cpu", "gpu"][..]),
        ] {
            if values.is_empty() || values.iter().any(|v| !allowed.contains(&v.as_str())) {
                return Err(format!(
                    "SolverSpec.{field} received {values:?}. Choose at least one of {}.",
                    allowed.join(", ")
                ));
            }
        }
        if self.modes == ["scalar"] {
            Ok(false)
        } else if self.modes == ["O", "X"] || self.modes == ["X", "O"] {
            Ok(true)
        } else {
            Err(format!(
                "SolverSpec.modes received {:?}. Use 'scalar' alone or both 'O' and 'X'.",
                self.modes
            ))
        }
    }
}

fn startup_error(r: &Registration, error: String) -> String {
    if error.contains("cancelled") {
        return error;
    }
    let hint = if error.contains("No module named 'pytrazers")
        || error.contains("No module named pytrazers")
    {
        format!("Install pytrazers in this exact environment or choose a different Python path. Verify with \"{}\" -m pip show pytrazers.", r.python)
    } else if error.contains("Expected one installed entry point") {
        format!("Check that exactly one package in this environment provides '{}' in the pytrazers.raytracers entry point group.", r.source.trim_start_matches("entry:"))
    } else if error.contains("ModuleNotFoundError") || error.contains("ImportError") {
        "Check the solver's dependencies in this Python environment.".into()
    } else if error.contains("AttributeError") && error.contains("has no attribute 'spec'") {
        "The solver instance must expose a pytrazers.SolverSpec as 'spec'.".into()
    } else if error.contains("has no attribute") && !r.source.starts_with("entry:") {
        format!(
            "Check Class Name. '{}' must be a class or factory in the selected file.",
            r.factory
        )
    } else if error.contains("timed out") {
        "The worker did not respond within 45 seconds. Check for blocking imports or initialization.".into()
    } else if error.contains("SyntaxError") {
        "Correct the Python syntax error in the file shown above.".into()
    } else {
        "Check that this interpreter can import the selected solver and create it without arguments.".into()
    };
    format!(
        "Python path: {}\nSolver: {}\n{}\n{hint}",
        r.python,
        r.source,
        error.trim()
    )
}

impl Worker {
    pub fn open(r: &Registration, ctl: &Control) -> Result<(Self, Report)> {
        r.validate()?;
        if ctl.cancelled() {
            return Err("Python raytrace cancelled.".into());
        }
        let dir = JobDir::new().map_err(|e| {
            format!(
                "Cannot create a temporary Python worker folder in {}. {e}",
                std::env::temp_dir().display()
            )
        })?;
        let capacity =
            (BatchResources::current().working_bytes / 16).clamp(1024 * 1024, 128 * 1024 * 1024);
        let buffer = |name| {
            file(&dir, name, capacity).map_err(|e| {
                format!(
                    "Cannot create Python buffer {} ({capacity} bytes). {e}",
                    dir.path().join(name).display()
                )
            })
        };
        let io = buffer("legs.bin")?;
        let scratch = buffer("queries.bin")?;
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
        let (done, stderr_done) = mpsc::channel();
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
            let _ = done.send(());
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
        let mut w = Self {
            child,
            replies,
            logs,
            stderr_done,
            io,
            scratch,
            capacity,
            protocol: 1,
            multi: false,
            max_hops: 1,
            shared: vec![],
            grids: vec![],
            pending: Pending::default(),
            host_ms: 0.,
            last_backend: String::new(),
            _dir: dir,
        };
        let hello = w.recv(ctl, true).map_err(|e| startup_error(r, e))?;
        if hello["op"] != "hello" || hello["protocol"] != 1 {
            return Err(format!(
                "Expected pytrazers protocol 1 from '{}'. Received operation {} and protocol {}.",
                r.python, hello["op"], hello["protocol"]
            ));
        }
        let mut spec: Spec = serde_json::from_value(hello["spec"].clone())
            .map_err(|e| format!("Invalid SolverSpec for '{}'. {e}", r.source))?;
        let split = spec.check()?;
        if hello["protocols"]
            .as_array()
            .is_some_and(|versions| versions.iter().any(|v| v == 2))
        {
            w.multi = hello["multi"].as_bool().unwrap_or(false);
            if w.multi || !spec.shared_fields.is_empty() {
                w.protocol = 2;
            }
            for field in &spec.shared_fields {
                if !matches!(field.as_str(), "ne" | "field") || w.shared.contains(field) {
                    return Err(format!("Invalid or duplicate shared field '{field}'."));
                }
                w.shared.push(field.clone());
            }
        }
        spec.multi = w.multi;
        let text = |k: &str| hello[k].as_str().unwrap_or_default().to_owned();
        let report = Report {
            protocol: w.protocol,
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
                    // The two pipe readers finish in either order. Keep the
                    // interpreter diagnostic even if stdout closed first.
                    let _ = self.stderr_done.recv_timeout(Duration::from_millis(200));
                    return Err(format!(
                        "Python worker exited. {}",
                        self.logs.lock().unwrap().trim()
                    ));
                }
            }
        }
    }
    fn hops(&self, s: &Settings) -> usize {
        if self.multi {
            s.max_hops.min(self.max_hops).min(s.max_legs).max(1)
        } else {
            1
        }
    }
    pub fn rows(&self, s: &Settings) -> usize {
        let hops = self.hops(s);
        let bytes = 128 + 24 * 1024;
        // A v2 count per launch plus a full vertex budget for *every* leg.
        // For extremely long paths fall back to individual calls.
        if hops > (self.capacity - 4) / bytes {
            return self.capacity / bytes;
        }
        self.capacity / (4 + hops * bytes)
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
        self.max_hops = max_hops;
        let mut grids = json!({});
        for field in &self.shared {
            match super::grids::snapshot(self._dir.path(), field, air, ctl) {
                Ok(Some(meta)) => {
                    grids[field] = meta;
                    self.grids.push(field.clone());
                }
                Err(e) if ctl.cancelled() => return Err(e.to_string()),
                Err(e) => log::warn!("Cannot share {field} grid, using host queries: {e}"),
                Ok(None) => {}
            }
        }
        self.send(
            json!({"op":"prepare","protocol":self.protocol,"grids":grids,"geometry":geometry,"backend":backend,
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
            let start = Instant::now();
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
                            crate::predict::Ground::SOILGRIDS
                            | crate::predict::Ground::COMBINED => 3.,
                            _ => 4.,
                        };
                        Vec3(soil.epsilon, soil.sigma, index)
                    }
                    _ => return Err("Unknown Python field query.".into()),
                };
                put(&mut b, a);
            }
            self.host_ms += start.elapsed().as_secs_f64() * 1000.;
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
    ) -> Result<(Vec<Leg>, String, Performance)> {
        let start = Instant::now();
        let mut timing = Performance::default();
        if ctl.cancelled() {
            return Err("Python raytrace cancelled.".into());
        }
        let mut slots = Vec::with_capacity(shots.len());
        let mut missing = Vec::new();
        for &shot in shots {
            let saved = if shot.hop > 1 {
                self.pending.take(s, shot)
            } else {
                None
            };
            if saved.is_none() {
                missing.push(shot);
            } else {
                timing.reused += 1;
            }
            slots.push(saved);
        }
        if missing.is_empty() {
            return Ok((
                slots.into_iter().flatten().collect(),
                self.last_backend.clone(),
                timing,
            ));
        }
        let shots = &missing[..];
        let hops = self.hops(s);
        let multi = hops > 1
            && hops <= (self.capacity - 4) / (128 + 24 * 1024)
            && shots.iter().all(|shot| shot.hop < hops);
        self.host_ms = 0.;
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
        self.send(json!({"op":"trace","multi":multi,"max_hops":hops,"count":shots.len(),"mhz":s.mhz,"step_km":s.step_km,"tolerance":s.tolerance,"paths":s.paths}))?;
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
        let results = if multi {
            parse_paths(&data, shots, s, hops, &mut self.pending, self.capacity)?
        } else {
            (parse(&data, shots, s.paths)?, shots.len())
        };
        let mut incoming = results.0.into_iter();
        let legs = slots
            .into_iter()
            .map(|v| v.unwrap_or_else(|| incoming.next().unwrap()))
            .collect();
        self.last_backend = backend.clone();
        let time = |name: &str| {
            done[name]
                .as_f64()
                .filter(|&v| (0.0..1e10).contains(&v))
                .unwrap_or_default()
                * 1000.
        };
        let count = |name: &str| done[name].as_u64().unwrap_or_default().min(1 << 45) as usize;
        timing.batches = 1;
        timing.legs = results.1;
        timing.compute_ms = ms;
        timing.codec_ms = time("codec_s");
        timing.remote_ms = time("remote_s");
        timing.local_ms = time("local_s");
        timing.remote_points = count("remote_points");
        timing.local_points = count("local_points");
        timing.requests = count("requests");
        timing.host_ms = self.host_ms;
        timing.elapsed_ms = start.elapsed().as_secs_f64() * 1000.;
        Ok((legs, backend, timing))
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
fn parse_paths(
    mut b: &[u8],
    shots: &[ExternalLaunch],
    settings: &Settings,
    limit: usize,
    pending: &mut Pending,
    capacity: usize,
) -> Result<(Vec<Leg>, usize)> {
    let mut counts = Vec::with_capacity(shots.len());
    for shot in shots {
        let n = u32::from_le_bytes(take(&mut b)?) as usize;
        if n == 0 || n > limit.saturating_sub(shot.hop - 1) {
            return Err("Invalid Python trajectory length.".into());
        }
        counts.push(n);
    }
    let mut roots = Vec::with_capacity(shots.len());
    let mut count = 0;
    for (&shot, n) in shots.iter().zip(counts) {
        let mut launch = shot;
        for j in 0..n {
            let leg = parse_leg(&mut b, &launch, settings.paths)?;
            let next = if j + 1 < n {
                Some(reflected(launch, &leg)?)
            } else {
                None
            };
            if j == 0 {
                roots.push(leg);
            } else {
                pending.store(settings, launch, leg, capacity);
            }
            if let Some(next) = next {
                launch = next;
            }
            count += 1;
        }
    }
    if !b.is_empty() {
        return Err("Trailing Python trajectory data.".into());
    }
    Ok((roots, count))
}

fn parse_leg(b: &mut &[u8], shot: &ExternalLaunch, paths: bool) -> Result<Leg> {
    let stop = match u32::from_le_bytes(take(b)?) {
        0 => Stop::Ground,
        1 => Stop::Escape,
        2 => Stop::Limit,
        3 => Stop::Missing,
        4 => Stop::Numerical,
        5 => Stop::Unsupported,
        _ => return Err("Unknown Python stop code.".into()),
    };
    let n = u32::from_le_bytes(take(b)?) as usize;
    if n > 1024 || n > b.len() / 24 {
        return Err("Invalid Python path length.".into());
    }
    let end = vector(b)?;
    let direction = vector(b)?;
    let mut leg = Leg::external(stop, end, direction, vec![]);
    leg.apex = vector(b)?;
    leg.range_km = double(b)?;
    leg.length_km = double(b)?;
    leg.group_km = double(b)?;
    leg.phase_km = double(b)?;
    let absorption = double(b)?;
    let spreading = double(b)?;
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
            "Invalid Python leg. Check ECEF km, forward unit direction, path and distances.".into(),
        );
    }
    leg.steps = n;
    if paths {
        leg.path.push(shot.start);
    }
    for _ in 0..n {
        let p = vector(b)?;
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
    Ok(leg)
}

fn parse(mut b: &[u8], shots: &[ExternalLaunch], paths: bool) -> Result<Vec<Leg>> {
    let mut legs = Vec::with_capacity(shots.len());
    for shot in shots {
        let leg = parse_leg(&mut b, shot, paths)?;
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
    fn reject_bad_multihop_counts_and_exits() {
        let s = Settings {
            paths: false,
            ..Settings::default()
        };
        for n in [0u32, 2, 4] {
            let mut b = n.to_le_bytes().to_vec();
            b.extend(1u32.to_le_bytes()); // escape
            b.extend(0u32.to_le_bytes());
            for vector in [launch().start, launch().direction, launch().start] {
                put(&mut b, vector);
            }
            for number in [0_f64, 0., 0., 0., -1., -1.] {
                b.extend(number.to_le_bytes());
            }
            assert!(parse_paths(&b, &[launch()], &s, 3, &mut Pending::default(), 4096).is_err());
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
        example_fans(false);
    }

    #[test]
    #[ignore = "requires PYTRAZERS_PYTHON with examples/numba and its reference packages"]
    fn accelerated_example_fans() {
        example_fans(true);
    }

    fn example_fans(accelerated: bool) {
        use super::super::super::{medium, Drivers, Env, Ground, Input, SoilSource};
        use crate::ionoconfig::{IonoConfig, ModelType};
        use hf_raytracers::Geometry;
        let time = chrono::DateTime::from_timestamp(1781976600, 0).unwrap();
        let ctl = Control::default().with_timeout(Duration::from_secs(240));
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
        let examples = if accelerated {
            [
                ("hamiltonian-numba", "volume"),
                ("ionotrace-numba", "volume"),
            ]
        } else {
            [("snell", "sweep"), ("hamiltonian", "volume")]
        };
        for (name, geometry) in examples {
            let r = Registration {
                python: std::env::var("PYTRAZERS_PYTHON").unwrap(),
                source: format!("entry:{name}"),
                factory: "Solver".into(),
                ..Default::default()
            };
            let started = Instant::now();
            let (mut w, report) = Worker::open(&r, &ctl).unwrap();
            let hops = if accelerated { 2 } else { 1 };
            w.prepare(&air, &ctl, geometry, "cpu", time.timestamp(), hops)
                .unwrap();
            eprintln!("{name} setup {:?}", started.elapsed());
            let s = Settings {
                max_hops: hops,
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
            let mut rays = rays;
            if report.split {
                rays = rays
                    .into_iter()
                    .flat_map(|l| {
                        [
                            ExternalLaunch { mode: Mode::O, ..l },
                            ExternalLaunch { mode: Mode::X, ..l },
                        ]
                    })
                    .collect();
            }
            let (legs, backend, timing) = w.trace(&air, &s, &rays, &ctl).unwrap();
            eprintln!("{name} cold {timing:?}");
            if accelerated {
                assert_eq!(w.protocol, 2);
                assert!(w.multi);
                assert!(timing.local_points > 0);
                assert_eq!(timing.requests, 0);
                let next: Vec<_> = rays
                    .iter()
                    .zip(&legs)
                    .filter(|(_, l)| l.stop == Stop::Ground)
                    .map(|(&shot, leg)| reflected(shot, leg).unwrap())
                    .collect();
                assert_eq!(timing.legs, rays.len() + next.len());
                let (continued, _, reuse) = w.trace(&air, &s, &next, &ctl).unwrap();
                assert_eq!(continued.len(), next.len());
                assert_eq!(reuse.batches, 0);
                assert_eq!(reuse.reused, next.len());
                let (_, _, warm) = w.trace(&air, &s, &rays, &ctl).unwrap();
                eprintln!("{name} warm {warm:?}");
                let different = Settings {
                    mhz: 8.,
                    ..s.clone()
                };
                let (_, _, changed) = w.trace(&air, &different, &next, &ctl).unwrap();
                assert_eq!(changed.reused, 0);

                // Same SDK and entry, forced down the single-leg host-sampling
                // path. Compare both hops at the same carrier and model epoch.
                let before = Instant::now();
                let (mut baseline, _) = Worker::open(&r, &ctl).unwrap();
                baseline.protocol = 1;
                baseline.multi = false;
                baseline.shared.clear();
                baseline
                    .prepare(&air, &ctl, geometry, "cpu", time.timestamp(), hops)
                    .unwrap();
                eprintln!("{name} protocol 1 setup {:?}", before.elapsed());
                let mut expected = rays.clone();
                for pass in ["cold", "warm"] {
                    let mut total = Performance::default();
                    for observed in [&legs, &continued] {
                        let (actual, _, stats) = baseline.trace(&air, &s, &expected, &ctl).unwrap();
                        total.add(&stats);
                        assert_eq!(observed.len(), actual.len());
                        let mut error: f64 = 0.;
                        for (a, b) in actual.iter().zip(observed) {
                            assert_eq!(a.stop, b.stop);
                            error = error.max((a.end - b.end).norm());
                        }
                        eprintln!("{name} maximum endpoint difference {error:.6} km");
                        if !report.split {
                            assert!(error < 0.001);
                        }
                        expected = expected
                            .iter()
                            .zip(&actual)
                            .filter(|(_, leg)| leg.stop == Stop::Ground)
                            .map(|(&shot, leg)| reflected(shot, leg).unwrap())
                            .collect();
                    }
                    expected.clone_from(&rays);
                    assert!(total.requests > 0);
                    eprintln!("{name} protocol 1 {pass} {total:?}");
                }
            }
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
