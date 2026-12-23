//! The private, length-delimited pipe protocol of the native compiler child.

use std::io::{self, Read, Write};

pub(crate) const MAX_BLOB: usize = 128 * 1024 * 1024;
pub(crate) const STEP: u8 = 1;

/// Only the data the child needs for native compilation, independent of the Rust contract.
pub(crate) struct Request {
    pub triple: String,
    pub cpu: String,
    pub module: String,
    pub optimize: u8,
    pub debug_info: u8,
}

impl Request {
    pub fn write(&self, mut to: impl Write) -> io::Result<()> {
        to.write_all(&[self.optimize, self.debug_info])?;
        write_blob(&mut to, self.triple.as_bytes())?;
        write_blob(&mut to, self.cpu.as_bytes())?;
        write_blob(&mut to, self.module.as_bytes())
    }

    pub fn read(mut from: impl Read) -> io::Result<Self> {
        let mut settings = [0; 2];
        from.read_exact(&mut settings)?;
        Ok(Self {
            optimize: settings[0],
            debug_info: settings[1],
            triple: read_text(&mut from)?,
            cpu: read_text(&mut from)?,
            module: read_text(&mut from)?,
        })
    }
}

/// A complete terminal response after zero or more flushed progress messages.
pub(crate) enum Reply {
    Compiled {
        llvm: String,
        artifact: Vec<u8>,
        metadata: Vec<u8>,
        diagnostics: Vec<u8>,
    },
    Missing(String),
    Version(String),
    Refused(Vec<u8>),
}

impl Reply {
    pub fn write(&self, to: &mut impl Write) -> io::Result<()> {
        match self {
            Self::Compiled {
                llvm,
                artifact,
                metadata,
                diagnostics,
            } => {
                to.write_all(&[2])?;
                write_blob(to, llvm.as_bytes())?;
                write_blob(to, artifact)?;
                write_blob(to, metadata)?;
                write_blob(to, diagnostics)?;
            }
            Self::Missing(message) => {
                to.write_all(&[3])?;
                write_blob(to, message.as_bytes())?;
            }
            Self::Version(message) => {
                to.write_all(&[4])?;
                write_blob(to, message.as_bytes())?;
            }
            Self::Refused(diagnostics) => {
                to.write_all(&[5])?;
                write_blob(to, diagnostics)?;
            }
        }
        to.flush()
    }

    pub fn read(tag: u8, from: &mut impl Read) -> io::Result<Self> {
        Ok(match tag {
            2 => Self::Compiled {
                llvm: read_text(from)?,
                artifact: read_blob(from)?,
                metadata: read_blob(from)?,
                diagnostics: read_blob(from)?,
            },
            3 => Self::Missing(read_text(from)?),
            4 => Self::Version(read_text(from)?),
            5 => Self::Refused(read_blob(from)?),
            _ => return Err(malformed("unknown native compiler reply")),
        })
    }
}

pub(crate) fn read_tag(from: &mut impl Read) -> io::Result<u8> {
    let mut tag = [0];
    from.read_exact(&mut tag)?;
    Ok(tag[0])
}

pub(crate) fn write_blob(to: &mut impl Write, bytes: &[u8]) -> io::Result<()> {
    if bytes.len() > MAX_BLOB {
        return Err(malformed("native compiler field exceeds the size limit"));
    }
    to.write_all(&(bytes.len() as u32).to_le_bytes())?;
    to.write_all(bytes)
}

fn read_blob(from: &mut impl Read) -> io::Result<Vec<u8>> {
    let mut size = [0; 4];
    from.read_exact(&mut size)?;
    let size = u32::from_le_bytes(size) as usize;
    if size > MAX_BLOB {
        return Err(malformed("native compiler field exceeds the size limit"));
    }
    let mut bytes = vec![0; size];
    from.read_exact(&mut bytes)?;
    Ok(bytes)
}

pub(crate) fn read_text(from: &mut impl Read) -> io::Result<String> {
    String::from_utf8(read_blob(from)?)
        .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))
}

fn malformed(reason: &'static str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, reason)
}
