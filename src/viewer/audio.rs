//! F3 on a sound file: its waveform, read from WAV, FLAC, MP3 or Ogg Vorbis.
//! Each is decoded whole once, keeping only the loudest and quietest sample of
//! each stretch - a few thousand pairs, whatever the length.

use std::io::Cursor;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, channel};

/// Pairs kept at most. More than any terminal is wide, so every column has
/// its own stretch; when a file has more, neighbours are merged.
const PEAKS_KEPT: usize = 8192;

/// A sound file, as the viewer draws it.
#[derive(Clone, Debug)]
pub struct Audio {
    /// The lowest and highest sample of each stretch, from -1 to 1, in order.
    pub peaks: Vec<(f32, f32)>,
    /// Frames - one sample from each channel - in the whole file.
    pub frames: u64,
    pub sample_rate: u32,
    pub channels: u16,
    pub format: &'static str,
}

impl Audio {
    /// How long it plays, in seconds.
    pub fn seconds(&self) -> f64 {
        self.frames as f64 / f64::from(self.sample_rate.max(1))
    }

    /// The lowest and highest sample across `columns` stretches of the file,
    /// one per column - merged from the peaks kept, or one kept peak spread
    /// over columns when the file is short.
    pub fn columns(&self, columns: usize) -> Vec<(f32, f32)> {
        let count = self.peaks.len();
        if count == 0 {
            return vec![(0.0, 0.0); columns];
        }
        (0..columns)
            .map(|column| {
                let from = column * count / columns;
                let to = ((column + 1) * count / columns).max(from + 1).min(count);
                self.peaks[from..to].iter().fold((f32::MAX, f32::MIN), |(low, high), &(min, max)| (low.min(min), high.max(max)))
            })
            .collect()
    }
}

/// A sound being decoded on its own thread. Dropped - the viewer closed or
/// moved on - it tells the thread to stop.
pub struct AudioLoading {
    pub receiver: Receiver<Option<Audio>>,
    stop: Arc<AtomicBool>,
}

impl Drop for AudioLoading {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

/// Decode `bytes` on a thread of its own, the waveform sent when done.
pub fn load_audio_in_background(bytes: Vec<u8>) -> AudioLoading {
    let (sender, receiver) = channel();
    let stop = Arc::new(AtomicBool::new(false));
    let stopping = Arc::clone(&stop);
    std::thread::spawn(move || {
        let _ = sender.send(decode(&bytes, &stopping));
    });
    AudioLoading { receiver, stop }
}

/// The peaks gathered as samples come, with a stretch that doubles whenever
/// too many are kept, so memory stays fixed for a file of unknown length.
struct Peaks<'a> {
    /// Set when the sound is no longer wanted; looked at once a stretch.
    stop: &'a AtomicBool,
    stopped: bool,
    stretch: u64,
    in_stretch: u64,
    low: f32,
    high: f32,
    kept: Vec<(f32, f32)>,
    samples: u64,
}

impl<'a> Peaks<'a> {
    fn new(stop: &'a AtomicBool) -> Self {
        Peaks {
            stop,
            stopped: false,
            stretch: 256,
            in_stretch: 0,
            low: f32::MAX,
            high: f32::MIN,
            kept: Vec::new(),
            samples: 0,
        }
    }

    fn push(&mut self, sample: f32) {
        self.samples += 1;
        self.low = self.low.min(sample);
        self.high = self.high.max(sample);
        self.in_stretch += 1;
        if self.in_stretch == self.stretch {
            self.close();
        }
    }

    fn close(&mut self) {
        if self.in_stretch == 0 {
            return;
        }
        self.stopped = self.stop.load(Ordering::Relaxed);
        self.kept.push((self.low, self.high));
        (self.low, self.high, self.in_stretch) = (f32::MAX, f32::MIN, 0);
        if self.kept.len() == PEAKS_KEPT * 2 {
            self.kept = self.kept.chunks(2).map(|pair| pair.iter().fold((f32::MAX, f32::MIN), |(low, high), &(min, max)| (low.min(min), high.max(max)))).collect();
            self.stretch *= 2;
        }
    }

    fn finish(mut self, sample_rate: u32, channels: u16, format: &'static str) -> Option<Audio> {
        self.close();
        (!self.stopped && sample_rate > 0 && channels > 0 && self.samples > 0).then(|| Audio {
            peaks: self.kept,
            frames: self.samples / u64::from(channels),
            sample_rate,
            channels,
            format,
        })
    }
}

/// Which of the formats read `bytes` look like, from their first bytes - quick,
/// so the viewer knows to wait for a waveform. Whether they decode is the
/// thread's to find.
pub fn sound_format(bytes: &[u8]) -> Option<&'static str> {
    if bytes.len() >= 12 && &bytes[..4] == b"RIFF" && &bytes[8..12] == b"WAVE" {
        Some("WAV")
    } else if bytes.starts_with(b"fLaC") {
        Some("FLAC")
    } else if bytes.starts_with(b"OggS") {
        Some("Ogg Vorbis")
    } else if nanomp3::detect(bytes) {
        Some("MP3")
    } else {
        None
    }
}

/// `bytes` as sound, if they are one of the formats read and decode.
#[cfg(test)]
pub fn load_audio(bytes: &[u8]) -> Option<Audio> {
    decode(bytes, &AtomicBool::new(false))
}

fn decode(bytes: &[u8], stop: &AtomicBool) -> Option<Audio> {
    let peaks = Peaks::new(stop);
    match sound_format(bytes)? {
        "WAV" => wav(bytes, peaks),
        "FLAC" => flac(bytes, peaks),
        "Ogg Vorbis" => vorbis(bytes, peaks),
        _ => mp3(bytes, peaks),
    }
}

/// A WAV's samples: PCM of 8 to 32 bits, or 32-bit float.
fn wav(bytes: &[u8], mut peaks: Peaks<'_>) -> Option<Audio> {
    let le16 = |at: usize| bytes.get(at..at + 2).map(|b| u16::from_le_bytes([b[0], b[1]]));
    let le32 = |at: usize| bytes.get(at..at + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]));
    let mut at = 12;
    let mut format = None;
    while at + 8 <= bytes.len() {
        let id = &bytes[at..at + 4];
        let size = le32(at + 4)? as usize;
        let body = at + 8;
        if id == b"fmt " {
            let mut tag = le16(body)?;
            // WAVE_FORMAT_EXTENSIBLE names its format in its subformat's
            // first two bytes.
            if tag == 0xfffe {
                tag = le16(body + 24)?;
            }
            format = Some((tag, le16(body + 2)?, le32(body + 4)?, le16(body + 14)?));
        } else if id == b"data" {
            let (tag, channels, rate, bits) = format?;
            let data = &bytes[body..(body + size).min(bytes.len())];
            let read: fn(&[u8]) -> f32 = match (tag, bits) {
                (1, 8) => |b| (f32::from(b[0]) - 128.0) / 128.0,
                (1, 16) => |b| f32::from(i16::from_le_bytes([b[0], b[1]])) / 32768.0,
                (1, 24) => |b| (i32::from_le_bytes([0, b[0], b[1], b[2]]) >> 8) as f32 / 8_388_608.0,
                (1, 32) => |b| i32::from_le_bytes([b[0], b[1], b[2], b[3]]) as f32 / 2_147_483_648.0,
                (3, 32) => |b| f32::from_le_bytes([b[0], b[1], b[2], b[3]]).clamp(-1.0, 1.0),
                _ => return None,
            };
            for sample in data.chunks_exact(usize::from(bits / 8)) {
                peaks.push(read(sample));
                if peaks.stopped {
                    return None;
                }
            }
            return peaks.finish(rate, channels, "WAV");
        }
        // Chunks are padded to an even length.
        at = body.checked_add(size)?.checked_add(size & 1)?;
    }
    None
}

fn flac(bytes: &[u8], mut peaks: Peaks<'_>) -> Option<Audio> {
    let mut reader = claxon::FlacReader::new(Cursor::new(bytes)).ok()?;
    let info = reader.streaminfo();
    let scale = (1u64 << (info.bits_per_sample - 1)) as f32;
    for sample in reader.samples() {
        // A damaged tail still shows what came before it.
        let Ok(sample) = sample else { break };
        peaks.push(sample as f32 / scale);
        if peaks.stopped {
            return None;
        }
    }
    peaks.finish(info.sample_rate, info.channels as u16, "FLAC")
}

fn vorbis(bytes: &[u8], mut peaks: Peaks<'_>) -> Option<Audio> {
    let mut reader = lewton::inside_ogg::OggStreamReader::new(Cursor::new(bytes)).ok()?;
    while let Ok(Some(packet)) = reader.read_dec_packet_itl()
        && !peaks.stopped
    {
        packet.iter().for_each(|&sample| peaks.push(f32::from(sample) / 32768.0));
    }
    peaks.finish(reader.ident_hdr.audio_sample_rate, u16::from(reader.ident_hdr.audio_channels), "Ogg Vorbis")
}

fn mp3(bytes: &[u8], mut peaks: Peaks<'_>) -> Option<Audio> {
    let mut reader = nanomp3::SliceReader::<f32>::new(bytes);
    let mut buffer = vec![0f32; 8192];
    while let Ok(read @ 1..) = reader.read(&mut buffer)
        && !peaks.stopped
    {
        buffer[..read].iter().for_each(|&sample| peaks.push(sample));
    }
    let channels = reader.channels().map_or(0, |channels| u16::from(channels.num()));
    peaks.finish(reader.sample_rate(), channels, "MP3")
}

/// What the status bar says of a sound: its format, rate, channels and
/// length - "MP3 44.1 kHz, stereo, 3:05".
pub fn audio_label(audio: &Audio) -> String {
    let rate = format!("{:.1}", f64::from(audio.sample_rate) / 1000.0);
    let rate = rate.strip_suffix(".0").unwrap_or(&rate);
    let channels = match audio.channels {
        1 => t!("mono").to_string(),
        2 => t!("stereo").to_string(),
        count => t!("Channels: {count}", count),
    };
    format!("{} {rate} kHz, {channels}, {}", audio.format, clock(audio.seconds()))
}

/// `seconds` as a clock shows it: 3:05, or 1:02:09 past an hour.
pub fn clock(seconds: f64) -> String {
    let whole = seconds.round() as u64;
    let (hours, minutes, seconds) = (whole / 3600, whole / 60 % 60, whole % 60);
    if hours > 0 { format!("{hours}:{minutes:02}:{seconds:02}") } else { format!("{minutes}:{seconds:02}") }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// A 16-bit PCM WAV of `samples`, interleaved over `channels`.
    pub(crate) fn wav_of(samples: &[i16], channels: u16, rate: u32) -> Vec<u8> {
        let data: Vec<u8> = samples.iter().flat_map(|sample| sample.to_le_bytes()).collect();
        let mut bytes = Vec::new();
        bytes.extend_from_slice(b"RIFF");
        bytes.extend_from_slice(&(36 + data.len() as u32).to_le_bytes());
        bytes.extend_from_slice(b"WAVEfmt ");
        bytes.extend_from_slice(&16u32.to_le_bytes());
        bytes.extend_from_slice(&1u16.to_le_bytes());
        bytes.extend_from_slice(&channels.to_le_bytes());
        bytes.extend_from_slice(&rate.to_le_bytes());
        bytes.extend_from_slice(&(rate * u32::from(channels) * 2).to_le_bytes());
        bytes.extend_from_slice(&(channels * 2).to_le_bytes());
        bytes.extend_from_slice(&16u16.to_le_bytes());
        // A chunk before the samples, of odd length, as players skip.
        bytes.extend_from_slice(b"LIST");
        bytes.extend_from_slice(&3u32.to_le_bytes());
        bytes.extend_from_slice(b"abc\0");
        bytes.extend_from_slice(b"data");
        bytes.extend_from_slice(&(data.len() as u32).to_le_bytes());
        bytes.extend_from_slice(&data);
        bytes
    }

    #[test]
    fn a_wav_reads_as_its_length_and_peaks() {
        // One second of stereo at 8 kHz: silent, then loud in its second half.
        let samples: Vec<i16> = (0..16_000)
            .map(|index| {
                if index < 8000 {
                    0
                } else if index % 2 == 0 {
                    16384
                } else {
                    -32768
                }
            })
            .collect();
        let audio = load_audio(&wav_of(&samples, 2, 8000)).expect("a WAV");
        assert_eq!((audio.format, audio.channels, audio.sample_rate, audio.frames), ("WAV", 2, 8000, 8000));
        assert_eq!(clock(audio.seconds()), "0:01");
        let columns = audio.columns(4);
        assert_eq!(columns[0], (0.0, 0.0));
        assert_eq!(columns[3], (-1.0, 0.5));
    }

    #[test]
    fn peaks_stay_few_however_long_the_sound() {
        let stop = AtomicBool::new(false);
        let mut peaks = Peaks::new(&stop);
        (0..10_000_000).for_each(|index| peaks.push(if index == 9_999_999 { 1.0 } else { 0.0 }));
        let audio = peaks.finish(44_100, 1, "test").unwrap();
        assert!(audio.peaks.len() <= PEAKS_KEPT * 2, "{}", audio.peaks.len());
        assert_eq!(audio.frames, 10_000_000);
        // The last sample's peak survives the merging.
        assert_eq!(audio.columns(80)[79].1, 1.0);
    }

    #[test]
    fn what_is_not_sound_is_not_read_as_one() {
        assert!(load_audio(b"").is_none());
        assert!(load_audio(&[0u8; 4096]).is_none());
        assert!(load_audio(b"RIFF\0\0\0\0WAVEjunk").is_none());
        assert!(load_audio(b"fLaC not really").is_none());
        assert!(load_audio(b"OggS not really").is_none());
        // An empty WAV has nothing to draw.
        assert!(load_audio(&wav_of(&[], 1, 8000)).is_none());
    }

    /// Each format decodes its second of sound - silent, then a tone - to
    /// its length and shape. Made with ffmpeg; the MP3 and Vorbis encoders
    /// pad a little, so length is near, not exact.
    #[test]
    fn mp3_flac_and_vorbis_decode_to_their_waveform() {
        for (file, format, rate) in [("tone.mp3", "MP3", 8000), ("tone.flac", "FLAC", 4000), ("tone.ogg", "Ogg Vorbis", 16_000)] {
            let bytes = std::fs::read(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/viewer/testdata").join(file)).unwrap();
            let audio = load_audio(&bytes).unwrap_or_else(|| panic!("{file} did not decode"));
            assert_eq!((audio.format, audio.sample_rate, audio.channels), (format, rate, 1), "{file}");
            assert!((audio.seconds() - 1.0).abs() < 0.1, "{file}: {} seconds", audio.seconds());
            let columns = audio.columns(10);
            let loudness = |(low, high): (f32, f32)| high.max(-low);
            assert!(loudness(columns[1]) < 0.05, "{file} is silent at first: {:?}", columns[1]);
            assert!((0.6..=1.0).contains(&loudness(columns[8])), "{file} is loud later: {:?}", columns[8]);
        }
    }

    /// A sound no longer wanted stops decoding and sends nothing.
    #[test]
    fn a_stopped_decode_gives_up() {
        let stop = AtomicBool::new(true);
        assert!(decode(&wav_of(&[1; 4096], 1, 8000), &stop).is_none());
        // A sound in the background still arrives.
        let loading = load_audio_in_background(wav_of(&[1; 4096], 1, 8000));
        assert!(loading.receiver.recv().unwrap().is_some());
    }

    #[test]
    fn a_clock_reads_minutes_and_hours() {
        assert_eq!(clock(0.0), "0:00");
        assert_eq!(clock(185.4), "3:05");
        assert_eq!(clock(3729.0), "1:02:09");
    }
}
