//! Read only the unencrypted TLS ClientHello hostname. TLS payloads are never
//! decrypted or changed; the original buffered bytes are forwarded verbatim.
#[derive(Debug, PartialEq, Eq)]
pub enum Hello {
    NeedMore,
    Host(String),
    NoHost,
}
pub const MAX_HELLO: usize = 65_536;

pub fn hostname(bytes: &[u8]) -> Hello {
    let mut offset = 0;
    let mut hello = Vec::new();
    loop {
        if bytes.len() > MAX_HELLO {
            return Hello::NoHost;
        }
        if bytes.len() < offset + 5 {
            return Hello::NeedMore;
        }
        if bytes[offset] != 22 || bytes[offset + 1] != 3 {
            return Hello::NoHost;
        }
        let len = u16::from_be_bytes([bytes[offset + 3], bytes[offset + 4]]) as usize;
        if len == 0 || len > 18_432 {
            return Hello::NoHost;
        }
        if bytes.len() < offset + 5 + len {
            return Hello::NeedMore;
        }
        hello.extend_from_slice(&bytes[offset + 5..offset + 5 + len]);
        offset += 5 + len;
        if hello.len() < 4 {
            continue;
        }
        if hello[0] != 1 {
            return Hello::NoHost;
        }
        let size = u32::from_be_bytes([0, hello[1], hello[2], hello[3]]) as usize;
        if size > MAX_HELLO - 4 {
            return Hello::NoHost;
        }
        if hello.len() >= 4 + size {
            return parse_hello(&hello[4..4 + size])
                .map(Hello::Host)
                .unwrap_or(Hello::NoHost);
        }
    }
}

struct Reader<'a> {
    bytes: &'a [u8],
    offset: usize,
}
impl<'a> Reader<'a> {
    fn take(&mut self, size: usize) -> Option<&'a [u8]> {
        let end = self.offset.checked_add(size)?;
        let value = self.bytes.get(self.offset..end)?;
        self.offset = end;
        Some(value)
    }
    fn u8(&mut self) -> Option<usize> {
        Some(self.take(1)?[0] as usize)
    }
    fn u16(&mut self) -> Option<usize> {
        let b = self.take(2)?;
        Some(u16::from_be_bytes([b[0], b[1]]) as usize)
    }
}

fn parse_hello(bytes: &[u8]) -> Option<String> {
    let mut r = Reader { bytes, offset: 0 };
    r.take(34)?;
    let session = r.u8()?;
    r.take(session)?;
    let ciphers = r.u16()?;
    r.take(ciphers)?;
    let compression = r.u8()?;
    r.take(compression)?;
    let extensions = r.u16()?;
    let mut extensions = Reader {
        bytes: r.take(extensions)?,
        offset: 0,
    };
    while extensions.offset < extensions.bytes.len() {
        let kind = extensions.u16()?;
        let size = extensions.u16()?;
        let value = extensions.take(size)?;
        if kind != 0 {
            continue;
        }
        let mut names = Reader {
            bytes: value,
            offset: 0,
        };
        let list_size = names.u16()?;
        let mut names = Reader {
            bytes: names.take(list_size)?,
            offset: 0,
        };
        while names.offset < names.bytes.len() {
            let kind = names.u8()?;
            let size = names.u16()?;
            let name = names.take(size)?;
            if kind == 0 {
                let host = std::str::from_utf8(name).ok()?;
                if host.is_empty()
                    || host.len() > 253
                    || !host
                        .bytes()
                        .all(|c| c.is_ascii_alphanumeric() || c == b'.' || c == b'-')
                {
                    return None;
                }
                return Some(host.to_ascii_lowercase());
            }
        }
    }
    None
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    pub fn client_hello(host: &str) -> Vec<u8> {
        let mut name = vec![0];
        name.extend_from_slice(&(host.len() as u16).to_be_bytes());
        name.extend_from_slice(host.as_bytes());
        let mut sni = (name.len() as u16).to_be_bytes().to_vec();
        sni.extend(name);
        let mut ext = vec![0, 0];
        ext.extend_from_slice(&(sni.len() as u16).to_be_bytes());
        ext.extend(sni);
        let mut body = vec![3, 3];
        body.extend_from_slice(&[0; 32]);
        body.extend_from_slice(&[0, 0, 2, 0x13, 1, 1, 0]);
        body.extend_from_slice(&(ext.len() as u16).to_be_bytes());
        body.extend(ext);
        let mut hello = vec![
            1,
            0,
            ((body.len() >> 8) & 255) as u8,
            (body.len() & 255) as u8,
        ];
        hello.extend(body);
        let mut record = vec![22, 3, 1];
        record.extend_from_slice(&(hello.len() as u16).to_be_bytes());
        record.extend(hello);
        record
    }
    #[test]
    fn sni_survives_tcp_and_tls_record_fragmentation() {
        let hello = client_hello("updates.discord.com");
        for i in 0..hello.len() {
            assert_eq!(hostname(&hello[..i]), Hello::NeedMore);
        }
        assert_eq!(hostname(&hello), Hello::Host("updates.discord.com".into()));
        let body = &hello[5..];
        let mut split = vec![22, 3, 3, 0, 9];
        split.extend_from_slice(&body[..9]);
        split.extend_from_slice(&[22, 3, 3]);
        split.extend_from_slice(&((body.len() - 9) as u16).to_be_bytes());
        split.extend_from_slice(&body[9..]);
        assert_eq!(hostname(&split), Hello::Host("updates.discord.com".into()));
    }
    #[test]
    fn malformed_lengths_do_not_panic() {
        for bytes in [
            vec![23, 3, 3, 0, 1, 0],
            vec![22, 3, 3, 0, 4, 1, 255, 255, 255],
            vec![0; 100],
            client_hello("bad@host"),
        ] {
            assert_eq!(hostname(&bytes), Hello::NoHost);
        }
    }
}
