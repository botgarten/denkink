use crate::{RunArgs, sys::cmd};
use bench_core::Renderer;
use serde_json::{Value, json};

const LOCK: &str = include_str!("../../../Cargo.lock");
const CRATES: [&str; 7] = [
    "skia-safe",
    "skia-bindings",
    "vello_gpu",
    "vello_common",
    "kurbo",
    "wgpu",
    "rand_chacha",
];

fn locked(name: &str) -> Vec<&'static str> {
    let key = format!("name = \"{name}\"");
    let mut lines = LOCK.lines();
    let mut out = Vec::new();
    while let Some(l) = lines.next() {
        if l == key
            && let Some(v) = lines.next().and_then(|v| v.strip_prefix("version = "))
        {
            out.push(v.trim_matches('"'));
        }
    }
    out
}

pub fn describe(args: &RunArgs, backends: &[Box<dyn Renderer>]) -> Value {
    let sysctl = |k: &str| cmd("sysctl", &["-n", k]);
    let dir = env!("CARGO_MANIFEST_DIR");
    let git = |a: &[&str]| cmd("git", &[&["-C", dir], a].concat());
    let dirty = !git(&[
        "status",
        "--porcelain",
        "--",
        ":/crates",
        ":/Cargo.toml",
        ":/Cargo.lock",
    ])
    .is_empty();
    json!({
        "machine": sysctl("hw.model"),
        "cpu": sysctl("machdep.cpu.brand_string"),
        "cpu_cores": sysctl("hw.ncpu"),
        "gpu_cores": cmd("sh", &["-c", "ioreg -rc AGXAccelerator -d1 | sed -n 's/.*\"gpu-core-count\" = //p' | head -1"]),
        "ram_gb": sysctl("hw.memsize").parse::<u64>().unwrap_or(0) >> 30,
        "os": format!("{} {}", cmd("sw_vers", &["-productName"]), cmd("sw_vers", &["-productVersion"])),
        "rustc": cmd("rustc", &["--version"]),
        "power": cmd("sh", &["-c", "pmset -g batt | head -1"]),
        "power_mode": cmd("sh", &["-c", "pmset -g | awk '/powermode/ {print $2}'"]),
        "thermal": cmd("sh", &["-c", "pmset -g therm"]),
        "load_average": sysctl("vm.loadavg"),
        "git_revision": git(&["rev-parse", "HEAD"]),
        "git_dirty": dirty,
        "crates": CRATES.iter().map(|c| ((*c).to_string(), json!(locked(c)))).collect::<serde_json::Map<_, _>>(),
        "backends": backends.iter().map(|b| json!({
            "name": b.name(), "version": b.version(),
            "options": b.options().into_iter().map(|(k, v)| (k, json!(v))).collect::<serde_json::Map<_, _>>(),
        })).collect::<Vec<_>>(),
        "args": {
            "strokes": args.strokes, "size": [args.size.0, args.size.1], "seed": args.seed,
            "runs": args.runs, "alpha": args.alpha, "geometry": "stroke",
            "pass_seconds": args.pass_seconds, "min_frames": args.min_frames,
            "min_frames_fixed": args.min_frames_fixed,
            "modes": args.mode.iter().map(|m| m.name()).collect::<Vec<_>>(),
            "idle_seconds": args.idle_seconds,
        },
    })
}
