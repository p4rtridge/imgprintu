use std::error::Error;
use std::fs::{self, File};
use std::io::BufWriter;
use std::path::{Path, PathBuf};

use image::codecs::jpeg::JpegEncoder;
use image::codecs::png::{CompressionType, FilterType, PngEncoder};
use image::codecs::webp::WebPEncoder;

const USAGE: &str = "\
Usage: generate_fixtures [OPTIONS]

Options:
  --fixtures-dir <DIR>  Output/fixtures directory (default: <CARGO_MANIFEST_DIR>/tests/fixtures)
  --source <PATH>       Source image path (default: <fixtures-dir>/original.png)
  -h, --help            Print this help message";

#[derive(Debug, Eq, PartialEq)]
struct Config {
    fixtures_dir: PathBuf,
    source_path: PathBuf,
}

fn parse_args<I, S>(args: I, default_fixtures_dir: &Path) -> Result<Option<Config>, String>
where
    I: IntoIterator<Item = S>,
    S: AsRef<str>,
{
    let mut fixtures_dir: Option<PathBuf> = None;
    let mut source_path: Option<PathBuf> = None;

    let mut iter = args.into_iter();
    while let Some(raw) = iter.next() {
        let arg = raw.as_ref();
        match arg {
            "-h" | "--help" => return Ok(None),
            "--fixtures-dir" => {
                let value = iter
                    .next()
                    .ok_or_else(|| format!("missing value for --fixtures-dir\n\n{USAGE}"))?;
                let value = value.as_ref();
                if value.is_empty() {
                    return Err(format!("missing value for --fixtures-dir\n\n{USAGE}"));
                }
                fixtures_dir = Some(PathBuf::from(value));
            }
            "--source" => {
                let value = iter
                    .next()
                    .ok_or_else(|| format!("missing value for --source\n\n{USAGE}"))?;
                let value = value.as_ref();
                if value.is_empty() {
                    return Err(format!("missing value for --source\n\n{USAGE}"));
                }
                source_path = Some(PathBuf::from(value));
            }
            _ if arg.starts_with("--fixtures-dir=") => {
                let value = &arg["--fixtures-dir=".len()..];
                if value.is_empty() {
                    return Err(format!("missing value for --fixtures-dir\n\n{USAGE}"));
                }
                fixtures_dir = Some(PathBuf::from(value));
            }
            _ if arg.starts_with("--source=") => {
                let value = &arg["--source=".len()..];
                if value.is_empty() {
                    return Err(format!("missing value for --source\n\n{USAGE}"));
                }
                source_path = Some(PathBuf::from(value));
            }
            _ => {
                return Err(format!("unknown argument: {arg}\n\n{USAGE}"));
            }
        }
    }

    let fixtures_dir = fixtures_dir.unwrap_or_else(|| default_fixtures_dir.to_path_buf());
    let source_path = fixtures_dir.join(source_path.unwrap_or_else(|| "image_1.png".into()));

    Ok(Some(Config {
        fixtures_dir,
        source_path,
    }))
}

fn main() -> Result<(), Box<dyn Error>> {
    let default_fixtures_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
    let config = match parse_args(std::env::args().skip(1), &default_fixtures_dir) {
        Ok(Some(cfg)) => cfg,
        Ok(None) => {
            println!("{USAGE}");
            return Ok(());
        }
        Err(err) => return Err(err.into()),
    };

    let fixtures_dir = config.fixtures_dir;
    let source_path = config.source_path;
    let file_name = source_path
        .file_stem()
        .and_then(|s| s.to_str())
        .ok_or("source filename must be valid UTF-8")?;

    fs::create_dir_all(&fixtures_dir)?;

    let img = image::open(&source_path)?;
    let rgb = img.to_rgb8();

    // 1. JPEG variants at qualities 100, 85, 75
    for quality in [100u8, 85, 75] {
        let out_path = fixtures_dir.join(format!("{file_name}_q{quality}_jpeg.jpg"));
        let writer = BufWriter::new(File::create(&out_path)?);
        let encoder = JpegEncoder::new_with_quality(writer, quality);
        rgb.write_with_encoder(encoder)?;
        report(&out_path)?;
    }

    // 2. PNG variants (lossless; mapped to CompressionType Best / Default / Fast)
    let png_levels = [
        (100u8, CompressionType::Best),
        (85u8, CompressionType::Default),
        (75u8, CompressionType::Fast),
    ];
    for (label, compression) in png_levels {
        let out_path = fixtures_dir.join(format!("{file_name}_q{label}_png.png"));
        let writer = BufWriter::new(File::create(&out_path)?);
        let encoder = PngEncoder::new_with_quality(writer, compression, FilterType::Adaptive);
        img.write_with_encoder(encoder)?;
        report(&out_path)?;
    }

    // 3. WebP variant (image's WebPEncoder supports lossless VP8L only)
    let webp_path = fixtures_dir.join(format!("{file_name}_lossless_webp.webp"));
    let writer = BufWriter::new(File::create(&webp_path)?);
    let encoder = WebPEncoder::new_lossless(writer);
    img.write_with_encoder(encoder)?;
    report(&webp_path)?;

    Ok(())
}

fn report(path: &Path) -> Result<(), Box<dyn Error>> {
    let bytes = fs::metadata(path)?.len();
    let name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("<unknown>");
    println!("generated {name} ({bytes} bytes)");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_when_no_args() {
        let default_dir = Path::new("/repo/tests/fixtures");
        let cfg = parse_args(Vec::<&str>::new(), default_dir)
            .unwrap()
            .unwrap();
        assert_eq!(
            cfg,
            Config {
                fixtures_dir: PathBuf::from("/repo/tests/fixtures"),
                source_path: PathBuf::from("/repo/tests/fixtures/original.png"),
            }
        );
    }

    #[test]
    fn fixtures_dir_updates_default_source_path() {
        let default_dir = Path::new("/repo/tests/fixtures");
        let cfg = parse_args(["--fixtures-dir", "/tmp/out"], default_dir)
            .unwrap()
            .unwrap();
        assert_eq!(
            cfg,
            Config {
                fixtures_dir: PathBuf::from("/tmp/out"),
                source_path: PathBuf::from("/tmp/out/original.png"),
            }
        );
    }

    #[test]
    fn source_only_keeps_default_fixtures_dir() {
        let default_dir = Path::new("/repo/tests/fixtures");
        let cfg = parse_args(["--source", "/data/sample.png"], default_dir)
            .unwrap()
            .unwrap();
        assert_eq!(
            cfg,
            Config {
                fixtures_dir: PathBuf::from("/repo/tests/fixtures"),
                source_path: PathBuf::from("/data/sample.png"),
            }
        );
    }

    #[test]
    fn both_flags_space_and_equals_syntax() {
        let default_dir = Path::new("/repo/tests/fixtures");
        let cfg = parse_args(
            ["--fixtures-dir=/tmp/out", "--source=/data/img.png"],
            default_dir,
        )
        .unwrap()
        .unwrap();
        assert_eq!(
            cfg,
            Config {
                fixtures_dir: PathBuf::from("/tmp/out"),
                source_path: PathBuf::from("/data/img.png"),
            }
        );
    }

    #[test]
    fn help_returns_none() {
        let default_dir = Path::new("/repo/tests/fixtures");
        assert_eq!(parse_args(["--help"], default_dir).unwrap(), None);
        assert_eq!(parse_args(["-h"], default_dir).unwrap(), None);
    }

    #[test]
    fn missing_value_returns_error() {
        let default_dir = Path::new("/repo/tests/fixtures");
        assert!(parse_args(["--fixtures-dir"], default_dir).is_err());
        assert!(parse_args(["--source"], default_dir).is_err());
        assert!(parse_args(["--fixtures-dir="], default_dir).is_err());
        assert!(parse_args(["--source="], default_dir).is_err());
    }

    #[test]
    fn unknown_arg_returns_error() {
        let default_dir = Path::new("/repo/tests/fixtures");
        assert!(parse_args(["--unknown"], default_dir).is_err());
        assert!(parse_args(["positional"], default_dir).is_err());
    }
}
