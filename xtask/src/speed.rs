//! `cargo xtask speed [--pictures N] REPIXEL_CLI [MODEL...]`: how long each model takes on this computer, for
//! docs/speed.md.
//!
//! It runs a built `repixel-cli`, of any version, on copies of one sample picture and takes the time from one written
//! result to the next, so nothing in the app needs to report it and released versions can be measured too. The first
//! picture's time has the start, loading the model and choosing its kernels in it; the others are what each further
//! picture (for the slow models, each further tile) takes. A model that is not installed is named and passed over.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::SystemTime;

/// What is run for a model: always the same picture and settings, so runs can be compared.
struct Run {
    model: &'static str,
    sample: &'static str,
    options: &'static [&'static str],
}

/// The slow models get the part of the picture that is one tile for them, so a run takes minutes and not hours.
/// `fine-detail` names no version, which releases up to 0.6.0 do not know: it is the full one wherever that is installed.
const RUNS: [Run; 12] = [
    Run { model: "general", sample: COMPRESSED, options: &["--model", "general", "--scale", "4", "--detail", "full"] },
    Run { model: "photo", sample: COMPRESSED, options: &["--model", "photo", "--scale", "4", "--detail", "full", "--crop", FACE] },
    Run {
        model: "photo-faster",
        sample: COMPRESSED,
        options: &["--model", "photo", "--photo-version", "faster", "--scale", "4", "--detail", "full", "--crop", FACE],
    },
    Run { model: "web-photo", sample: COMPRESSED, options: &["--model", "web-photo", "--scale", "4", "--detail", "full", "--crop", FACE] },
    Run { model: "art", sample: COMPRESSED, options: &["--model", "art", "--scale", "4", "--detail", "full"] },
    Run { model: "text", sample: COMPRESSED, options: &["--model", "text", "--scale", "2", "--detail", "full", "--crop", FACE] },
    Run {
        model: "fine-detail",
        sample: COMPRESSED,
        options: &["--model", "fine-detail", "--scale", "4", "--creativity", "4", "--detail", "full", "--crop", ONE_TILE],
    },
    Run {
        model: "fine-detail-light",
        sample: COMPRESSED,
        options: &["--model", "fine-detail", "--fine-detail-version", "light", "--scale", "4", "--creativity", "4", "--detail", "full", "--crop", ONE_TILE],
    },
    Run { model: "faces", sample: COMPRESSED, options: &["--model", "general", "--scale", "4", "--detail", "full", "--crop", FACE, "--faces"] },
    Run {
        model: "compression",
        sample: COMPRESSED,
        options: &["--model", "general", "--scale", "4", "--detail", "full", "--crop", FACE, "--repair-compression", "100"],
    },
    Run { model: "dust", sample: ORIGINAL, options: &["--dust", "only", "--crop", "0,100,768,768"] },
    Run { model: "colorize", sample: ORIGINAL, options: &["--colorize", "only"] },
];
const COMPRESSED: &str = "sample-compressed.jpg";
const ORIGINAL: &str = "sample-original.jpg";
/// The face in the sample pictures, with some room around it.
const FACE: &str = "270,220,512,512";
/// The part of the picture that is one tile for Fine detail at 4×.
const ONE_TILE: &str = "400,350,256,256";

const SUFFIX: &str = "-timed";

/// Pictures in a run: the first, and three more to take the middle one of.
const PICTURES: usize = 4;

/// The seconds until the first picture was written, and those each further one took: the middle one, the least and the
/// most.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Times {
    first: f64,
    further: f64,
    least: f64,
    most: f64,
}

/// `args`: `[--pictures N] REPIXEL_CLI [MODEL...]`.
pub fn measure(root: &Path, args: impl Iterator<Item = String>) -> Result<(), String> {
    const USAGE: &str = "usage: cargo xtask speed [--pictures N] REPIXEL_CLI [MODEL...]";
    let mut args = args.peekable();
    let mut pictures = PICTURES;
    if args.next_if(|a| a == "--pictures").is_some() {
        pictures = args.next().and_then(|n| n.parse().ok()).filter(|&n| n >= 2).ok_or("--pictures takes a number from 2 up")?;
    }
    let cli = PathBuf::from(args.next().ok_or(USAGE)?);
    let wanted: Vec<String> = args.collect();
    if let Some(unknown) = wanted.iter().find(|w| RUNS.iter().all(|r| r.model != w.as_str())) {
        return Err(format!("no model is called {unknown}; there are {}", RUNS.map(|r| r.model).join(", ")));
    }
    let version = Command::new(&cli).arg("--version").output().map_err(|e| format!("{}: {e}", cli.display()))?;
    println!("{}, {pictures} pictures a model. Leave the computer alone while this runs.\n", String::from_utf8_lossy(&version.stdout).trim());
    println!("| Model | First picture | Each further picture | Least to most |\n|---|---|---|---|");
    let folder = std::env::temp_dir().join(format!("repixel-speed-{}", std::process::id()));
    for run in RUNS.iter().filter(|r| wanted.is_empty() || wanted.iter().any(|w| w == r.model)) {
        let times = time(run, &cli, &root.join("samples").join(run.sample), &folder, pictures);
        // The folder holds only what `time` put there.
        let _ = std::fs::remove_dir_all(&folder);
        match times {
            Ok(t) => println!("| {} | {:.1} s | {:.1} s | {:.1} to {:.1} s |", run.model, t.first, t.further, t.least, t.most),
            Err(why) => println!("| {} | not measured: {why} | | |", run.model),
        }
    }
    Ok(())
}

fn time(run: &Run, cli: &Path, sample: &Path, folder: &Path, pictures: usize) -> Result<Times, String> {
    let results = folder.join("results");
    std::fs::create_dir_all(&results).map_err(|e| format!("{}: {e}", results.display()))?;
    let copies: Vec<PathBuf> = (1..=pictures).map(|n| folder.join(format!("{n}.jpg"))).collect();
    for copy in &copies {
        std::fs::copy(sample, copy).map_err(|e| format!("{}: {e}", sample.display()))?;
    }
    let start = SystemTime::now();
    // As JPEG, since writing a large PNG takes longer than the fast models do.
    let done = Command::new(cli)
        .arg("upscale")
        .args(run.options)
        .args(["--format", "jpeg", "--suffix", SUFFIX, "--out"])
        .arg(&results)
        .args(&copies)
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("{}: {e}", cli.display()))?;
    if !done.status.success() {
        let said = String::from_utf8_lossy(&done.stderr);
        // An option that an older version does not know is told in a first line, everything else in the last one.
        let why = said.lines().find(|l| l.starts_with("error: ")).or(said.lines().last());
        return Err(why.unwrap_or("it failed without a word").trim().to_owned());
    }
    let written = (1..=pictures)
        .map(|n| std::fs::metadata(results.join(format!("{n}{SUFFIX}.jpg"))).and_then(|m| m.modified()))
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| format!("a result is missing: {e}"))?;
    times(start, &written)
}

/// The times of a run that began at `start` and wrote its results at `written`, in order.
fn times(start: SystemTime, written: &[SystemTime]) -> Result<Times, String> {
    let begins = std::iter::once(&start).chain(written);
    let seconds = begins
        .zip(written)
        .map(|(from, to)| to.duration_since(*from).map(|d| d.as_secs_f64()))
        .collect::<Result<Vec<_>, _>>()
        .map_err(|_| "the results were not written in order")?;
    let (&first, further) = seconds.split_first().ok_or("nothing was written")?;
    let mut further = further.to_vec();
    further.sort_by(f64::total_cmp);
    match (further.get(further.len() / 2), further.first(), further.last()) {
        (Some(&middle), Some(&least), Some(&most)) => Ok(Times { first, further: middle, least, most }),
        _ => Err("one picture is too few".to_owned()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn written_after(seconds: &[u64]) -> Result<Times, String> {
        let start = SystemTime::UNIX_EPOCH;
        let written: Vec<_> = seconds.iter().map(|&s| start + Duration::from_secs(s)).collect();
        times(start, &written)
    }

    #[test]
    fn neither_the_first_picture_nor_one_slow_one_counts_for_the_others() {
        let steady = written_after(&[60, 70, 80, 90, 100]).unwrap();
        let slow_first = written_after(&[600, 610, 620, 630, 640]).unwrap();
        let one_slow = written_after(&[60, 70, 120, 130, 140]).unwrap();
        assert!(slow_first.first > steady.first);
        assert_eq!((steady.further, steady.further), (slow_first.further, one_slow.further));
        assert!(one_slow.most > steady.most, "the slow one is still seen");
    }
}
