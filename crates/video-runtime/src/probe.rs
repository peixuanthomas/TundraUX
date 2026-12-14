use super::*;
use serde_json::Value;
use std::path::Path;

fn ratio(value: &Value, separator: char) -> Option<[u32; 2]> {
    let (a, b) = value.as_str()?.split_once(separator)?;
    let pair = [a.parse().ok()?, b.parse().ok()?];
    (!pair.contains(&0)).then_some(pair)
}

impl Source {
    pub fn open(path: &Path, cancelled: impl Fn() -> bool) -> Result<Self, Error> {
        if cancelled() {
            return Err(Error::Cancelled);
        }
        let path = std::path::absolute(path).map_err(|_| Error::Read)?;
        check_file(&path)?;
        let directory = tools::directory()?;
        if cancelled() {
            return Err(Error::Cancelled);
        }
        let entries = concat!(
            "stream=codec_type,width,height,display_aspect_ratio,avg_frame_rate,r_frame_rate,duration:",
            "stream_disposition=attached_pic:stream_side_data=rotation:format=duration,format_name"
        );
        let mut child = spawn(
            Command::new(directory.join(tools::FFPROBE))
                .args(INPUT_OPTIONS)
                .args(["-show_entries", entries, "-of", "json", "-i"])
                .arg(&path),
        )?;
        let mut bytes = Vec::new();
        let mut chunk = [0; 4096];
        let start = Instant::now();
        loop {
            if cancelled() {
                return Err(Error::Cancelled);
            }
            if start.elapsed() > STALL_LIMIT || bytes.len() > 64 * 1024 {
                return Err(Error::Unsupported);
            }
            match child
                .read_stdout_timeout(&mut chunk, IO_WAIT)
                .map_err(|_| Error::Read)?
            {
                Some(0) => break,
                Some(n) => bytes.extend_from_slice(&chunk[..n]),
                None => {}
            }
        }
        if !child.wait().is_ok_and(|status| status.success()) {
            return Err(Error::Unsupported);
        }
        let info = serde_json::from_slice(&bytes).map_err(|_| Error::Unsupported)?;
        Self::from_probe(path, directory.join(tools::FFMPEG), &info).ok_or(Error::Unsupported)
    }

    fn from_probe(path: PathBuf, ffmpeg: PathBuf, info: &Value) -> Option<Self> {
        let streams = info["streams"].as_array()?;
        let video = streams
            .iter()
            .find(|s| s["codec_type"] == "video" && s["disposition"]["attached_pic"] != 1)?;
        let seconds: f64 = video["duration"]
            .as_str()
            .or_else(|| info["format"]["duration"].as_str())?
            .parse()
            .ok()?;
        let duration = Duration::try_from_secs_f64(seconds).ok()?;
        let mut width = u32::try_from(video["width"].as_u64()?).ok()?;
        let mut height = u32::try_from(video["height"].as_u64()?).ok()?;
        if duration.is_zero() || width == 0 || height == 0 {
            return None;
        }
        if let Some([x, y]) = ratio(&video["display_aspect_ratio"], ':') {
            width = (f64::from(height) * f64::from(x) / f64::from(y))
                .round()
                .max(1.) as u32;
        }
        // FFmpeg applies the display matrix automatically before scaling.
        if video["side_data_list"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|v| v["rotation"].as_i64())
            .any(|degrees| degrees.rem_euclid(180) == 90)
        {
            std::mem::swap(&mut width, &mut height);
        }
        Some(Self {
            path,
            ffmpeg,
            duration,
            size: [width, height],
            frame_rate: ratio(&video["avg_frame_rate"], '/')
                .or_else(|| ratio(&video["r_frame_rate"], '/'))
                .unwrap_or([30, 1]),
            mpeg_stream: matches!(
                info["format"]["format_name"].as_str(),
                Some("mpeg" | "mpegts")
            ),
            audio: streams.iter().any(|s| s["codec_type"] == "audio"),
        })
    }
}

pub(super) fn check_file(path: &Path) -> Result<(), Error> {
    platform::validate_no_follow_path(path, true).map_err(|_| Error::Read)?;
    if !path.is_file() {
        return Err(Error::Read);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn display_dimensions_follow_rotation_and_pixel_aspect_not_cover_art() {
        let info = json!({
            "format":{"duration":"3.250"},
            "streams":[
                {"codec_type":"audio"},
                {"codec_type":"video","width":128,"height":128,"disposition":{"attached_pic":1}},
                {"codec_type":"video","width":720,"height":576,"display_aspect_ratio":"16:9",
                 "side_data_list":[{"rotation":-90}],"avg_frame_rate":"25/1"}
            ]
        });
        let source = Source::from_probe(PathBuf::new(), PathBuf::new(), &info).unwrap();
        assert_eq!(source.duration, Duration::from_millis(3250));
        assert!(source.audio);
        assert_eq!(source.size, [576, 1024]);
        assert_eq!(source.fitted_size([1200, 640]), [360, 640]);
        assert_eq!(source.frame_rate, [25, 1]);
    }

    #[test]
    fn ogg_uses_the_stream_rate_when_the_average_is_missing() {
        let info = json!({
            "format":{"duration":"3.52", "format_name":"ogg"},
            "streams":[{"codec_type":"video","width":352,"height":288,
                        "avg_frame_rate":"0/0","r_frame_rate":"25/1"}]
        });
        let source = Source::from_probe(PathBuf::new(), PathBuf::new(), &info).unwrap();
        assert_eq!(source.frame_rate, [25, 1]);
    }

    #[test]
    fn missing_duration_audio_only_and_empty_streams_are_rejected() {
        for info in [
            json!({"streams":[{"codec_type":"audio"}], "format":{"duration":"1"}}),
            json!({"streams":[{"codec_type":"video","width":4,"height":3}]}),
            json!({"streams":[]}),
        ] {
            assert!(Source::from_probe(PathBuf::new(), PathBuf::new(), &info).is_none());
        }
        assert_eq!(
            Source::open(Path::new("absent"), || true),
            Err(Error::Cancelled)
        );
    }
}
