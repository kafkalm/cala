// File paths belong to the PTY host, not the Electron viewer. Translate local
// PNGs to direct Kitty chunks before forwarding or buffering for reconnect.
use std::{fs, io::Read, path::Path};

const START: &[u8] = b"\x1b_G";
const END: &[u8] = b"\x1b\\";
const MAX_COMMAND: usize = 8192;
const LIMIT: u64 = 16 * 1024 * 1024;

#[derive(Default)]
pub(super) struct FileTransfers {
    pending: Vec<u8>,
}

impl FileTransfers {
    // Yield one expansion at a time so a batch of file commands still obeys
    // the PTY output channel's backpressure.
    pub fn push<'a>(&'a mut self, data: &'a [u8]) -> impl Iterator<Item = Vec<u8>> + 'a {
        let mut rest = data;
        std::iter::from_fn(move || {
            if rest.is_empty() {
                return None;
            }
            if self.pending.is_empty() && !rest.contains(&27) {
                return Some(std::mem::take(&mut rest).to_vec());
            }
            let mut out = Vec::with_capacity(rest.len());
            let cmd = &mut self.pending;
            while let Some((&byte, tail)) = rest.split_first() {
                rest = tail;

                if byte == 27 && !cmd.starts_with(START) {
                    out.append(cmd);
                }
                if cmd.is_empty() && byte != 27 {
                    out.push(byte);
                    continue;
                }
                cmd.push(byte);
                if START.starts_with(cmd) {
                    continue;
                }
                if !cmd.starts_with(START) || cmd.len() > MAX_COMMAND || matches!(byte, 0x18 | 0x1a)
                {
                    out.append(cmd);
                } else if byte == b';' {
                    // Pass direct graphics through as soon as we see the header.
                    if !cmd[START.len()..cmd.len() - 1]
                        .split(|&b| b == b',')
                        .any(|pair| pair == b"t=f")
                    {
                        out.append(cmd);
                    }
                } else if let Some(body) = cmd[START.len()..].strip_suffix(END) {
                    if expand(body, &mut out).is_none() {
                        out.append(cmd);
                    }
                    cmd.clear();
                    break;
                }
            }
            Some(out)
        })
    }
}

fn expand(body: &[u8], out: &mut Vec<u8>) -> Option<()> {
    let (header, payload) = std::str::from_utf8(body).ok()?.split_once(';')?;
    let fields = header.split(',');
    if !fields.clone().any(|s| s == "f=100")
        || fields
            .clone()
            .any(|s| matches!(s.split_once('='), Some(("O" | "S" | "o", _))) || s == "m=1")
    {
        return None;
    }
    let name = base64::decode(payload).ok()?;
    let path = Path::new(std::str::from_utf8(&name).ok()?);
    if !path.is_absolute() || !fs::metadata(path).is_ok_and(|m| m.is_file() && m.len() <= LIMIT) {
        return None;
    }
    let mut png = Vec::new();
    fs::File::open(path)
        .ok()?
        .take(LIMIT + 1)
        .read_to_end(&mut png)
        .ok()?;
    if png.len() as u64 > LIMIT || !png.starts_with(b"\x89PNG\r\n\x1a\n") {
        return None;
    }
    let first = fields
        .clone()
        .filter(|s| !matches!(*s, "t=f" | "m=0"))
        .collect::<Vec<_>>()
        .join(",");
    let quiet = fields
        .clone()
        .find(|s| s.starts_with("q="))
        .unwrap_or("q=0");
    // 3072 raw bytes encode to Kitty's maximum 4096 base64 bytes.
    let mut chunks = png.chunks(3072);
    let mut control = first.as_str();
    while let Some(chunk) = chunks.next() {
        let more = u8::from(chunks.len() > 0);
        out.extend_from_slice(
            format!("\x1b_G{control},m={more};{}\x1b\\", base64::encode(chunk)).as_bytes(),
        );
        control = quiet;
    }
    Some(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn through_pty(data: &[u8], size: usize) -> Vec<u8> {
        let mut files = FileTransfers::default();
        let mut bytes = Vec::new();
        for part in data.chunks(size) {
            bytes.extend(files.push(part).flatten());
        }
        bytes
    }

    #[test]
    fn ordinary_output_and_direct_graphics_pass_through() {
        let text = b"\x1b[0mhi\x1b_Gi=31,s=1,v=1,a=q,t=d,f=24;AAAA\x1b\\\x1b[c\x1b_Ga=d,d=I,i=42,q=2\x1b\\";
        assert_eq!(through_pty(text, 1), text);
    }

    #[test]
    fn local_png_survives_packet_boundaries_and_preserves_placement() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("logo 图.png");
        let name = base64::encode(path.to_str().unwrap());
        let cmd = format!("A\x1b_Ga=T,f=100,i=42,C=1,q=2,t=f;{name}\x1b\\B");
        let mut png = b"\x89PNG\r\n\x1a\n".to_vec();
        png.resize(3100, 7);
        fs::write(&path, &png).unwrap();
        let expected = format!(
            "A\x1b_Ga=T,f=100,i=42,C=1,q=2,m=1;{}\x1b\\\x1b_Gq=2,m=0;{}\x1b\\B",
            base64::encode(&png[..3072]),
            base64::encode(&png[3072..])
        );
        for size in [1, 11, cmd.len()] {
            assert_eq!(through_pty(cmd.as_bytes(), size), expected.as_bytes());
        }
        fs::write(&path, b"not a PNG").unwrap();
        assert_eq!(through_pty(cmd.as_bytes(), 3), cmd.as_bytes());
    }
}
