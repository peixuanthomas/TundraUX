use super::Error;
use std::sync::Arc;

const CHUNK: usize = 64 * 1024;

#[derive(Default)]
pub(super) struct Stream {
    bytes: Vec<u8>,
    end: usize,
    payload: Option<std::ops::Range<usize>>,
}

impl Stream {
    pub fn buffer(&mut self) -> &mut [u8] {
        self.bytes.resize(self.end + CHUNK, 0);
        &mut self.bytes[self.end..]
    }

    pub fn advance(&mut self, count: usize) {
        self.end += count;
    }

    pub fn finished(&self) -> bool {
        matches!(&self.bytes[..self.end], b"" | b"\r\n--ffmpeg\r\n")
    }

    pub fn next(&mut self) -> Result<Option<Arc<[u8]>>, Error> {
        let input = &self.bytes[..self.end];
        if self.payload.is_none() {
            // Only inspect FFmpeg's multipart header. JPEG data can contain arbitrary bytes.
            let header = &input[..input.len().min(512)];
            let Some(split) = header.windows(4).position(|b| b == b"\r\n\r\n") else {
                return if input.len() >= 512 {
                    Err(Error::Decode)
                } else {
                    Ok(None)
                };
            };
            let len = std::str::from_utf8(&header[..split])
                .ok()
                .and_then(|s| {
                    s.lines()
                        .find_map(|line| line.strip_prefix("Content-length: "))
                })
                .and_then(|s| s.parse::<usize>().ok())
                .filter(|n| (4..=12 * 1024 * 1024).contains(n))
                .ok_or(Error::Decode)?;
            let start = split + 4;
            self.payload = Some(start..start + len);
        }
        let range = self.payload.as_ref().unwrap();
        let Some(frame) = input.get(range.clone()) else {
            return Ok(None);
        };
        if !frame.starts_with(&[0xff, 0xd8, 0xff]) || !frame.ends_with(&[0xff, 0xd9]) {
            return Err(Error::Decode);
        }
        let frame = Arc::from(frame);
        self.bytes.copy_within(range.end..self.end, 0);
        self.end -= range.end;
        self.payload = None;
        Ok(Some(frame))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn handles_split_headers_adjacent_frames_and_the_final_boundary() {
        let mut stream = Stream::default();
        let part = b"--ffmpeg\r\nContent-length: 5\r\n\r\n\xff\xd8\xff\xff\xd9";
        let bytes = [part.as_slice(), b"\r\n", part, b"\r\n--ffmpeg\r\n"].concat();
        for &b in &bytes[..24] {
            stream.buffer()[0] = b;
            stream.advance(1);
            assert!(stream.next().unwrap().is_none());
        }
        let rest = &bytes[24..];
        stream.buffer()[..rest.len()].copy_from_slice(rest);
        stream.advance(rest.len());
        for _ in 0..2 {
            assert_eq!(&*stream.next().unwrap().unwrap(), b"\xff\xd8\xff\xff\xd9");
        }
        assert!(stream.next().unwrap().is_none());
        assert!(stream.finished());
    }

    #[test]
    fn rejects_invalid_lengths_and_damaged_payloads() {
        for data in [
            &b"Content-length: 99999999\r\n\r\n"[..],
            b"Content-length: 5\r\n\r\nhello",
            &[b'x'; 512],
        ] {
            let mut stream = Stream::default();
            stream.buffer()[..data.len()].copy_from_slice(data);
            stream.advance(data.len());
            assert_eq!(stream.next(), Err(Error::Decode));
        }
    }
}
