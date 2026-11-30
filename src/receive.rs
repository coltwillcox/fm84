//! Alt+Shift+Q, the reverse of Alt+Q: a phone on the same network sends files
//! into the panel's directory. Its own server, on a system-given port and an
//! unguessable path, gives the phone a page to pick files, and takes each as
//! its own request: raw bytes, name in the path. Each is written beside its
//! target and moved there once whole, so an abandoned upload leaves nothing; a
//! taken name gets a numbered sibling, never overwritten. Until Esc.

use crate::share::{Request, read_request};
use std::io::{self, Read, Write};
use std::net::{IpAddr, SocketAddr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::Duration;

/// Concurrent uploads: the page sends one at a time, and more than a few is not
/// a phone.
const AT_ONCE: usize = 4;

/// The server's events. Each incoming file has its own id, for concurrent
/// uploads.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Update {
    /// A file is coming, with this name and size.
    Started { id: u64, name: String, size: u64 },
    /// This many bytes have arrived.
    Got { id: u64, got: u64 },
    /// It is complete, and in place at `path`.
    Saved { id: u64, path: PathBuf, size: u64 },
    /// It failed, and why.
    Lost { id: u64, name: String, reason: String },
    /// The server could not go on.
    Failed(String),
}

/// A receiving directory. Dropped, it stops.
pub struct Receiving {
    pub dir: PathBuf,
    pub port: u16,
    token: String,
    pub updates: Receiver<Update>,
    stop: Arc<AtomicBool>,
}

impl Receiving {
    /// The URL a phone opens to send to it at `address`.
    pub fn url(&self, address: IpAddr) -> String {
        format!("http://{}/{}", SocketAddr::new(address, self.port), self.token)
    }
}

impl Drop for Receiving {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

/// Receive files into `dir` at `address` (every address for the unspecified
/// one), on a system-given port under a fresh random path; arrivals are
/// reported on its updates.
pub fn receive(dir: PathBuf, address: IpAddr) -> io::Result<Receiving> {
    let listener = TcpListener::bind(SocketAddr::new(address, 0))?;
    listener.set_nonblocking(true)?;
    let token = crate::share::token();
    let port = listener.local_addr()?.port();
    let stop = Arc::new(AtomicBool::new(false));
    let (sender, updates) = mpsc::channel();
    let shared = Arc::new(Shared {
        dir: dir.clone(),
        token: token.clone(),
        page: page(&dir),
        stop: Arc::clone(&stop),
        updates: sender,
        coming: AtomicUsize::new(0),
        next: AtomicU64::new(0),
    });
    std::thread::spawn(move || listen(listener, shared));
    Ok(Receiving { dir, port, token, updates, stop })
}

/// What each connection thread needs to answer.
struct Shared {
    dir: PathBuf,
    token: String,
    page: String,
    stop: Arc<AtomicBool>,
    updates: Sender<Update>,
    /// Files arriving now.
    coming: AtomicUsize,
    /// The next file's id.
    next: AtomicU64,
}

/// Accept connections until stopped, each on its own thread.
fn listen(listener: TcpListener, shared: Arc<Shared>) {
    while !shared.stop.load(Ordering::Relaxed) {
        match listener.accept() {
            Ok((stream, _)) => {
                let shared = Arc::clone(&shared);
                std::thread::spawn(move || answer(stream, &shared));
            }
            Err(error) if error.kind() == io::ErrorKind::WouldBlock => std::thread::sleep(Duration::from_millis(50)),
            Err(error) => {
                let _ = shared.updates.send(Update::Failed(error.to_string()));
                return;
            }
        }
    }
}

/// A plain text reply.
fn reply(stream: &mut TcpStream, status: &str, text: &str) {
    let _ = write!(
        stream,
        "HTTP/1.1 {status}\r\nContent-Type: text/plain; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\nCache-Control: no-store\r\n\r\n{text}",
        text.len()
    );
}

/// One connection: the page, a file uploaded under its path, or nothing.
fn answer(mut stream: TcpStream, shared: &Shared) {
    let _ = stream.set_nonblocking(false);
    let _ = stream.set_read_timeout(Some(Duration::from_secs(30)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(30)));
    let Some(request) = read_request(&mut stream) else {
        return;
    };
    let base = format!("/{}", shared.token);
    match (request.method.as_str(), request.path.strip_prefix(&base)) {
        ("GET", Some("" | "/")) => {
            let _ = write!(
                stream,
                "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\nCache-Control: no-store\r\n\r\n{}",
                shared.page.len(),
                shared.page
            );
        }
        ("PUT", Some(rest)) if rest.starts_with('/') && rest.len() > 1 => take(&mut stream, &request, &rest[1..], shared),
        _ => reply(&mut stream, "404 Not Found", ""),
    }
}

/// An uploaded file: name from the path, bytes from the body, as many as the
/// head says. Written beside its target and moved there whole.
fn take(stream: &mut TcpStream, request: &Request, encoded: &str, shared: &Shared) {
    let Some(name) = file_name(&percent_decoded(encoded)) else {
        return reply(stream, "400 Bad Request", t!("No name to save it under"));
    };
    // Its size, declared first: a body that only ends when the phone stops
    // could be anything.
    let Some(size) = request.header("Content-Length").and_then(|length| length.parse::<u64>().ok()) else {
        return reply(stream, "411 Length Required", t!("No size given"));
    };
    if let Some(free) = crate::fs_ops::free_space(&shared.dir)
        && size > free
    {
        let said = t!("Not enough room: {free} free", free = crate::utils::format_size(free));
        let _ = shared.updates.send(Update::Lost {
            id: shared.next.fetch_add(1, Ordering::Relaxed),
            name,
            reason: said.clone(),
        });
        return reply(stream, "507 Insufficient Storage", &said);
    }
    if shared.coming.fetch_add(1, Ordering::Relaxed) >= AT_ONCE {
        shared.coming.fetch_sub(1, Ordering::Relaxed);
        return reply(stream, "503 Service Unavailable", t!("Too many at once"));
    }
    let id = shared.next.fetch_add(1, Ordering::Relaxed);
    let _ = shared.updates.send(Update::Started { id, name: name.clone(), size });
    let outcome = save(stream, request, &name, size, id, shared);
    shared.coming.fetch_sub(1, Ordering::Relaxed);
    match outcome {
        Ok(path) => {
            let saved = path.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default();
            let _ = shared.updates.send(Update::Saved { id, path, size });
            reply(stream, "201 Created", &saved);
        }
        Err(error) => {
            let reason = error.to_string();
            let _ = shared.updates.send(Update::Lost { id, name, reason: reason.clone() });
            reply(stream, "500 Internal Server Error", &reason);
        }
    }
}

/// Write `size` bytes of body to a file beside the target, then move it there -
/// under a numbered name if the original is taken. Fewer than `size`, and
/// nothing is left.
fn save(stream: &mut TcpStream, request: &Request, name: &str, size: u64, id: u64, shared: &Shared) -> io::Result<PathBuf> {
    let wanted = shared.dir.join(name);
    let (temp, mut file) = crate::fs_ops::temp_beside(&wanted)?;
    let written = (|| -> io::Result<()> {
        let mut body = request.body_start.as_slice().chain(&mut *stream).take(size);
        let mut buffer = vec![0; 64 * 1024];
        let mut got = 0;
        while got < size {
            if shared.stop.load(Ordering::Relaxed) {
                return Err(io::Error::new(io::ErrorKind::Interrupted, t!("Stopped")));
            }
            let read = body.read(&mut buffer)?;
            if read == 0 {
                return Err(io::Error::new(io::ErrorKind::UnexpectedEof, t!("It stopped coming before its end")));
            }
            file.write_all(&buffer[..read])?;
            got += read as u64;
            let _ = shared.updates.send(Update::Got { id, got });
        }
        file.sync_all()
    })();
    drop(file);
    if let Err(error) = written {
        let _ = std::fs::remove_file(&temp);
        return Err(error);
    }
    // A name free now, placed only if still free.
    let mut tries = 0;
    loop {
        let target = if crate::fs_ops::path_exists(&wanted) {
            crate::fs_ops::free_name_among(&wanted, crate::fs_ops::path_exists)
        } else {
            wanted.clone()
        };
        match crate::fs_ops::try_place(&temp, &target, false) {
            Ok(()) => return Ok(target),
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists && tries < 5 => tries += 1,
            Err(error) => {
                let _ = std::fs::remove_file(&temp);
                return Err(error);
            }
        }
    }
}

/// Decode `%XX` in a path to bytes; invalid UTF-8 is repaired.
fn percent_decoded(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while at < bytes.len() {
        let hex = bytes.get(at + 1..at + 3).and_then(|pair| std::str::from_utf8(pair).ok()).filter(|pair| pair.chars().all(|c| c.is_ascii_hexdigit()));
        match (bytes[at], hex.and_then(|pair| u8::from_str_radix(pair, 16).ok())) {
            (b'%', Some(byte)) => {
                out.push(byte);
                at += 3;
            }
            (byte, _) => {
                out.push(byte);
                at += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// The name an upload called `sent` is saved under, in the directory and no
/// deeper: the last component of its path, with what no filesystem allows in a
/// name (separators, control characters, Windows' reserved signs) turned into
/// dashes, and length-limited. None for an empty or all-dots name.
pub fn file_name(sent: &str) -> Option<String> {
    let last = sent.rsplit(['/', '\\']).next().unwrap_or_default();
    let fit: String = last.chars().map(|c| if c.is_control() || "/\\:*?\"<>|".contains(c) { '-' } else { c }).collect();
    let fit = fit.trim().trim_end_matches(['.', ' ']).to_string();
    if fit.is_empty() || fit.chars().all(|c| c == '.') {
        return None;
    }
    Some(shortened(&fit, 255))
}

/// `name` at most `most` bytes, cut from the end of its stem so the extension
/// stays.
fn shortened(name: &str, most: usize) -> String {
    if name.len() <= most {
        return name.to_string();
    }
    let (stem, extension) = match name.rfind('.').filter(|&at| at > 0 && name.len() - at <= 16) {
        Some(at) => name.split_at(at),
        None => (name, ""),
    };
    let mut kept = String::new();
    for character in stem.chars() {
        if kept.len() + character.len_utf8() + extension.len() > most {
            break;
        }
        kept.push(character);
    }
    kept + extension
}

/// Text escaped for HTML, and as a double-quoted JavaScript string.
pub(crate) fn html(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}
pub(crate) fn script_string(text: &str) -> String {
    let mut out = String::from("\"");
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '<' => out.push_str("\\u003c"),
            c if c.is_control() => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// The phone's page: a button to pick files, each sent as chosen, with a
/// progress bar and the result - in fm84's language, drawn like fm84: the
/// theme's current colours in hard-edged pixels (notched borders, unblurred
/// shadows, a block bar, a pixel icon and scanlines).
fn page(dir: &Path) -> String {
    page_in(dir, crate::display::palette())
}

/// The page, in `palette`'s colours.
fn page_in(dir: &Path, palette: &crate::display::Palette) -> String {
    let into = dir.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_else(|| dir.display().to_string());
    let title = t!("Send files to fm84");
    let heading = t!("Into {dir}", dir = crate::utils::printable_name(&into));
    let fills = [
        ("%TITLE%", html(title)),
        ("%HEADING%", html(&heading)),
        ("%CHOOSE%", html(t!("Choose files"))),
        ("%SENT%", script_string(t!("Sent"))),
        ("%LOST%", script_string(t!("Not sent"))),
        ("%ICON%", pixel_icon()),
    ];
    let mut page = themed(PAGE, palette);
    for (place, fill) in fills {
        page = page.replace(place, &fill);
    }
    page
}

/// An fm84 page, with the stylesheet inserted at `%STYLE%` and `palette`'s
/// colours where the stylesheet asks.
pub(crate) fn themed(page: &str, palette: &crate::display::Palette) -> String {
    let colour = |colour: ratatui::style::Color, otherwise: &str| match colour {
        ratatui::style::Color::Rgb(red, green, blue) => format!("#{red:02x}{green:02x}{blue:02x}"),
        _ => otherwise.to_string(),
    };
    let fills = [
        ("%BG%", colour(palette.background, "#000000")),
        ("%CARD%", colour(palette.gutter, "#111111")),
        ("%TEXT%", colour(palette.file, "#cccccc")),
        ("%HEAD%", colour(palette.title, "#ff00ff")),
        ("%LINE%", colour(palette.border, "#7f3fd5")),
        ("%MUTED%", colour(palette.columns, "#00ffff")),
        ("%BUTTON%", colour(palette.selected_background, "#9400d3")),
        ("%ON_BUTTON%", colour(palette.selected_foreground, "#00ffff")),
        ("%BAR%", colour(palette.directory, "#ff00ff")),
        ("%TRACK%", colour(palette.selected_background_inactive, "#2d004b")),
        ("%OK%", colour(palette.columns, "#00ffff")),
        ("%NO%", colour(palette.rename_background, "#ff0080")),
    ];
    let mut page = page.replace("%STYLE%", STYLE);
    for (place, fill) in fills {
        page = page.replace(place, &fill);
    }
    page
}

/// An arrow up into a tray, one pixel per character, drawn as squares on a grid
/// without smoothing.
pub(crate) fn pixel_icon() -> String {
    const ICON: [&str; 10] = ["....##....", "...####...", "..######..", ".########.", "....##....", "....##....", "....##....", "#...##...#", "#........#", "##########"];
    let squares: String = ICON
        .iter()
        .enumerate()
        .flat_map(|(y, row)| row.bytes().enumerate().filter(|&(_, pixel)| pixel == b'#').map(move |(x, _)| format!(r#"<rect x="{x}" y="{y}" width="1" height="1"/>"#)))
        .collect();
    format!(r#"<svg class="icon" viewBox="0 0 10 10" shape-rendering="crispEdges" aria-hidden="true">{squares}</svg>"#)
}

/// The stylesheet the phone pages share: hard-edged pixels (notched borders,
/// unblurred shadows, a block bar) and scanlines, in the theme's colours at
/// each `%THEM%`.
const STYLE: &str = r#"<style>
:root{--bg:%BG%;--card:%CARD%;--text:%TEXT%;--head:%HEAD%;--line:%LINE%;--muted:%MUTED%;--button:%BUTTON%;--on-button:%ON_BUTTON%;--bar:%BAR%;--track:%TRACK%;--ok:%OK%;--no:%NO%;--px:4px}
*{box-sizing:border-box;border-radius:0}
html{background:var(--bg)}
body{margin:0;padding:calc(var(--px)*6) calc(var(--px)*5);min-height:100vh;background:var(--bg);color:var(--text);
 font:bold 15px/1.5 "Press Start 2P","VT323","Courier New",ui-monospace,monospace;-webkit-font-smoothing:none;font-smooth:never;letter-spacing:.04em}
body::after{content:"";position:fixed;inset:0;pointer-events:none;
 background:repeating-linear-gradient(to bottom,transparent 0 2px,rgba(0,0,0,.14) 2px 3px)}
/* Borders of square pixels with the corners left out, as a sprite has them. */
.pixel{background:var(--card);box-shadow:0 calc(var(--px)*-1) 0 0 var(--line),0 var(--px) 0 0 var(--line),calc(var(--px)*-1) 0 0 0 var(--line),var(--px) 0 0 0 var(--line)}
header{display:flex;gap:calc(var(--px)*4);align-items:center;margin-bottom:calc(var(--px)*7)}
.icon{width:calc(var(--px)*12);height:calc(var(--px)*12);fill:var(--head);flex:none;image-rendering:pixelated}
h1{margin:0;font-size:1.15em;line-height:1.3;text-transform:uppercase;color:var(--head);text-shadow:calc(var(--px)/2) calc(var(--px)/2) 0 var(--line)}
p{margin:calc(var(--px)*2) 0 0;color:var(--muted);word-break:break-all}
p::before{content:"> "}
label,button{display:block;width:calc(100% - var(--px)*2);border:0;font:inherit;text-align:center;padding:calc(var(--px)*5);margin:0 var(--px);text-transform:uppercase;font-size:1.1em;cursor:pointer;
 background:var(--button);color:var(--on-button);
 box-shadow:0 calc(var(--px)*-1) 0 0 var(--line),0 var(--px) 0 0 var(--line),calc(var(--px)*-1) 0 0 0 var(--line),var(--px) 0 0 0 var(--line),calc(var(--px)*2) calc(var(--px)*3) 0 0 var(--head)}
label:active,button:active{transform:translate(calc(var(--px)*2),calc(var(--px)*2));box-shadow:0 calc(var(--px)*-1) 0 0 var(--line),0 var(--px) 0 0 var(--line),calc(var(--px)*-1) 0 0 0 var(--line),var(--px) 0 0 0 var(--line)}
label::before,button::before{content:"[ "}label::after,button::after{content:" ]"}
ul{list-style:none;padding:0;margin:calc(var(--px)*9) var(--px) 0}
li{margin:0 0 calc(var(--px)*7);padding:calc(var(--px)*3);word-break:break-all}
.track{height:calc(var(--px)*4);margin:calc(var(--px)*3) 0 calc(var(--px)*2);background:var(--track)}
/* A bar in blocks, a gap between each, filled as the file goes. */
.fill{height:100%;width:0;background:repeating-linear-gradient(90deg,var(--bar) 0 calc(var(--px)*3),transparent calc(var(--px)*3) calc(var(--px)*4))}
.ok{color:var(--ok)}.ok::before{content:"✔ "}
.no{color:var(--no)}.no::before{content:"✘ "}
.blink{animation:blink 1s steps(1) infinite}@keyframes blink{50%{opacity:0}}
textarea{display:block;width:calc(100% - var(--px)*2);min-height:40vh;margin:0 var(--px) calc(var(--px)*7);padding:calc(var(--px)*3);border:0;resize:vertical;font:inherit;color:var(--text);outline:none}
button+button{margin-top:calc(var(--px)*6)}
</style>"#;

/// The page, colours and words filled in at each `%THEM%`.
const PAGE: &str = r#"<!doctype html>
<html><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1">
<meta name="theme-color" content="%BG%">
<title>%TITLE%</title>
%STYLE%</head><body>
<header>%ICON%<div><h1>%TITLE%</h1><p>%HEADING%</p></div></header>
<label>%CHOOSE%<input id="files" type="file" multiple hidden></label>
<ul id="list"></ul>
<script>
const sent=%SENT%, lost=%LOST%;
const files=document.getElementById("files"), list=document.getElementById("list");
files.onchange=async()=>{
  for(const file of [...files.files]){
    const item=document.createElement("li"), name=document.createElement("div"), track=document.createElement("div"), fill=document.createElement("div"), said=document.createElement("div");
    item.className="pixel"; track.className="pixel track"; fill.className="fill"; said.className="blink"; said.textContent="▮";
    name.textContent=file.name; track.append(fill); item.append(name,track,said); list.prepend(item);
    const shown=part=>fill.style.width=Math.floor(part*20)*5+"%";
    await new Promise(done=>{
      const request=new XMLHttpRequest();
      request.open("PUT",location.pathname.replace(/\/$/,"")+"/"+encodeURIComponent(file.name));
      request.upload.onprogress=e=>shown(e.total?e.loaded/e.total:0);
      request.onload=()=>{const ok=request.status<300;said.className=ok?"ok":"no";said.textContent=ok?sent:lost+": "+request.responseText;if(ok)shown(1);done();};
      request.onerror=()=>{said.className="no";said.textContent=lost;done();};
      request.send(file);
    });
  }
  files.value="";
};
</script></body></html>"#;

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::Ipv4Addr;

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("fm84-receive-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// A request as the page makes it; returns the status line and body.
    fn send(url: &str, method: &str, path: &str, head: &str, body: &[u8]) -> (String, String) {
        let rest = url.strip_prefix("http://").unwrap();
        let (host, base) = rest.split_at(rest.find('/').unwrap());
        let mut stream = TcpStream::connect(host).unwrap();
        stream.write_all(format!("{method} {base}{path} HTTP/1.1\r\nHost: {host}\r\n{head}\r\n").as_bytes()).unwrap();
        let _ = stream.write_all(body);
        let mut all = Vec::new();
        stream.read_to_end(&mut all).unwrap();
        let text = String::from_utf8_lossy(&all).into_owned();
        let (head, body) = text.split_once("\r\n\r\n").unwrap_or((&text, ""));
        (head.lines().next().unwrap_or_default().to_string(), body.to_string())
    }

    fn put(url: &str, name: &str, body: &[u8]) -> (String, String) {
        send(url, "PUT", &format!("/{name}"), &format!("Content-Length: {}\r\n", body.len()), body)
    }

    #[test]
    fn the_page_is_given_and_files_sent_are_saved() {
        let dir = scratch("saved");
        let receiving = receive(dir.clone(), IpAddr::V4(Ipv4Addr::UNSPECIFIED)).unwrap();
        let url = receiving.url(IpAddr::V4(Ipv4Addr::LOCALHOST));

        let (status, page) = send(&url, "GET", "", "", b"");
        assert!(status.contains("200"), "{status}");
        assert!(page.contains("type=\"file\" multiple") && page.contains("XMLHttpRequest"), "{page}");

        let photo: Vec<u8> = (0..300_000u32).map(|n| n as u8).collect();
        let (status, saved) = put(&url, "Dovolená%20%C4%8Daj.jpg", &photo);
        assert!(status.contains("201"), "{status}");
        assert_eq!(saved, "Dovolená čaj.jpg");
        assert_eq!(std::fs::read(dir.join("Dovolená čaj.jpg")).unwrap(), photo);
        // An empty file is a file.
        assert!(put(&url, "empty.txt", b"").0.contains("201"));
        assert_eq!(std::fs::read(dir.join("empty.txt")).unwrap(), b"");

        // The same name again: a numbered sibling, the first untouched.
        assert_eq!(put(&url, "empty.txt", b"second").1, "empty (2).txt");
        assert_eq!(std::fs::read(dir.join("empty.txt")).unwrap(), b"");

        let mut updates = Vec::new();
        while let Ok(update) = receiving.updates.recv_timeout(Duration::from_millis(500)) {
            updates.push(update);
        }
        let saved: Vec<PathBuf> = updates.iter().filter_map(|update| if let Update::Saved { path, .. } = update { Some(path.clone()) } else { None }).collect();
        assert_eq!(saved, [dir.join("Dovolená čaj.jpg"), dir.join("empty.txt"), dir.join("empty (2).txt")]);
        assert!(updates.contains(&Update::Started {
            id: 0,
            name: "Dovolená čaj.jpg".to_string(),
            size: 300_000
        }));

        // Anything but its own paths: nothing.
        let elsewhere = url.rsplit_once('/').unwrap().0.to_string() + "/guess";
        assert!(put(&elsewhere, "x", b"x").0.contains("404"));
        drop(receiving);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// A name containing a path, or one that would climb out, is saved in the
    /// directory only, by its sanitised last component; an empty one is
    /// refused.
    #[test]
    fn a_name_cannot_reach_outside_the_directory() {
        assert_eq!(file_name("../../etc/passwd").as_deref(), Some("passwd"));
        assert_eq!(file_name("..\\..\\evil.exe").as_deref(), Some("evil.exe"));
        assert_eq!(file_name("a:b*c?.txt").as_deref(), Some("a-b-c-.txt"));
        assert_eq!(file_name("line\nbreak.txt").as_deref(), Some("line-break.txt"));
        assert_eq!(file_name("..").as_deref(), None);
        assert_eq!(file_name("dir/").as_deref(), None);
        assert_eq!(file_name("   ").as_deref(), None);
        let long = format!("{}.jpg", "é".repeat(200));
        let short = file_name(&long).unwrap();
        assert!(short.len() <= 255 && short.ends_with(".jpg"), "{short}");

        let dir = scratch("outside");
        let inside = dir.join("in");
        std::fs::create_dir_all(&inside).unwrap();
        let receiving = receive(inside.clone(), IpAddr::V4(Ipv4Addr::LOCALHOST)).unwrap();
        let url = receiving.url(IpAddr::V4(Ipv4Addr::LOCALHOST));
        assert!(put(&url, "..%2Fescaped.txt", b"x").0.contains("201"));
        assert!(!dir.join("escaped.txt").exists() && inside.join("escaped.txt").exists());
        assert!(put(&url, "..", b"x").0.contains("400"));
        drop(receiving);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// A file that stops before its end - screen locked, Wi-Fi gone - leaves
    /// nothing behind, not even its start; one sent without a size is refused.
    #[test]
    fn a_file_given_up_on_leaves_nothing() {
        let dir = scratch("given-up");
        let receiving = receive(dir.clone(), IpAddr::V4(Ipv4Addr::LOCALHOST)).unwrap();
        let url = receiving.url(IpAddr::V4(Ipv4Addr::LOCALHOST));
        let rest = url.strip_prefix("http://").unwrap();
        let (host, base) = rest.split_at(rest.find('/').unwrap());
        let mut stream = TcpStream::connect(host).unwrap();
        stream.write_all(format!("PUT {base}/half.bin HTTP/1.1\r\nContent-Length: 100000\r\n\r\n").as_bytes()).unwrap();
        stream.write_all(&[7; 40_000]).unwrap();
        drop(stream);
        let mut lost = None;
        while let Ok(update) = receiving.updates.recv_timeout(Duration::from_secs(5)) {
            if let Update::Lost { name, .. } = update {
                lost = Some(name);
                break;
            }
        }
        assert_eq!(lost.as_deref(), Some("half.bin"));
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 0, "nothing left, not even a temporary");

        let (status, _) = send(&url, "PUT", "/no-size.bin", "Transfer-Encoding: chunked\r\n", b"3\r\nabc\r\n0\r\n\r\n");
        assert!(status.contains("411"), "{status}");
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 0);
        drop(receiving);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// The page uses the theme's colours: a dark theme's dark, a light one's
    /// light, each as the theme has it.
    #[test]
    fn the_page_is_in_the_themes_colours() {
        use crate::display::palette_of;
        use crate::options::Theme;
        let dir = Path::new("/home/me/inbox");
        let dark = page_in(dir, palette_of(Theme::Synthwave));
        assert!(dark.contains("--bg:#000000") && dark.contains("--head:#f222ff") && dark.contains(r##"name="theme-color" content="#000000""##), "{dark}");
        let light = page_in(dir, palette_of(Theme::CatppuccinLatte));
        assert!(light.contains("--bg:#eff1f5") && light.contains("--head:#8839ef"), "{light}");
        // No `%NAME%` placeholder left: a % in it is the page's own, as in
        // `50%`.
        let left = light.split('%').skip(1).step_by(2).find(|between| !between.is_empty() && between.chars().all(|c| c.is_ascii_uppercase() || c == '_'));
        assert_eq!(left, None, "every place filled in");
    }

    /// The page's text is in fm84's language, and a directory name can put
    /// nothing but its letters into the page.
    #[test]
    fn the_page_says_where_and_escapes_it() {
        let page = page(Path::new("/home/me/<img src=x onerror=alert(1)>"));
        assert!(!page.contains("<img src=x"), "{page}");
        assert!(page.contains("&lt;img src=x onerror=alert(1)&gt;"));
        assert!(page.contains("crispEdges") && page.contains("repeating-linear-gradient"), "drawn in pixels");
        // The quote escaped, and `<` too, so `</script>` cannot end the script.
        assert_eq!(script_string("a\"b</c"), "\"a\\\"b\\u003c/c\"");
    }
}
