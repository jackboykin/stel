use core::fmt;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ErrorKind {
    InvalidArgument,
    UnsupportedHardware,
    DiscoveryInvalid,
    DiscoveryChecksum,
    VbiosInvalid,
    AuxFailed,
    SinkInvalid,
    FirmwareMissing,
    FirmwareMalformed,
    OutOfVram,
    OutOfMemory,
    AddressSpaceFull,
    MappingConflict,
    PspTimeout,
    PspFailed,
    SmuTimeout,
    SmuFailed,
    ResetFailed,
    GmcTimeout,
    GcTimeout,
    MesTimeout,
    MesFailed,
    QueueTimeout,
    QueueFull,
    PlatformIo,
    Unsupported,
    PasidsExhausted,
    DisplayTimeout,
    LinkFailed,
    /// The card may still reach what failed, so it is abandoned, never reused.
    Lost,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Error {
    pub kind: ErrorKind,
    pub what: &'static str,
    pub at: u64,
    pub read: u64,
    pub want: Option<u64>,
}

pub trait Word: Copy {
    fn word(self) -> u64;
}

impl Word for super::reg::RegAt {
    fn word(self) -> u64 {
        u64::from(self.dword())
    }
}

macro_rules! word {
    ($($t:ty),*) => {$(
        impl Word for $t {
            fn word(self) -> u64 {
                self as u64
            }
        }
    )*};
}
word!(u8, u16, u32, u64, usize);

impl ErrorKind {
    pub fn at(self, what: &'static str, at: impl Word, read: impl Word) -> Error {
        Error {
            kind: self,
            what,
            at: at.word(),
            read: read.word(),
            want: None,
        }
    }
}

impl Error {
    pub fn want(self, want: impl Word) -> Self {
        Self {
            want: Some(want.word()),
            ..self
        }
    }
}

impl fmt::Display for ErrorKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::InvalidArgument => "invalid argument",
            Self::UnsupportedHardware => "unsupported hardware",
            Self::DiscoveryInvalid => "invalid ip discovery table",
            Self::DiscoveryChecksum => "ip discovery checksum mismatch",
            Self::VbiosInvalid => "invalid vbios image",
            Self::AuxFailed => "aux channel request failed",
            Self::SinkInvalid => "invalid data from the sink",
            Self::FirmwareMissing => "firmware missing",
            Self::FirmwareMalformed => "firmware malformed",
            Self::OutOfVram => "out of vram",
            Self::OutOfMemory => "out of host dma memory",
            Self::AddressSpaceFull => "address space full",
            Self::MappingConflict => "mapping conflict",
            Self::PspTimeout => "psp timed out",
            Self::PspFailed => "psp command failed",
            Self::SmuTimeout => "smu timed out",
            Self::SmuFailed => "smu message failed",
            Self::ResetFailed => "gpu reset failed",
            Self::GmcTimeout => "gmc timed out",
            Self::GcTimeout => "gc timed out",
            Self::MesTimeout => "mes timed out",
            Self::MesFailed => "mes command failed",
            Self::QueueTimeout => "queue fence timed out",
            Self::QueueFull => "queue full",
            Self::PlatformIo => "platform i/o failed",
            Self::Unsupported => "not supported by this host",
            Self::PasidsExhausted => "every pasid in use",
            Self::DisplayTimeout => "display block timed out",
            Self::LinkFailed => "link did not train",
            Self::Lost => "abandoned: the card may still reach it",
        })
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{}: {} at {:#x} read {:#x}",
            self.kind, self.what, self.at, self.read
        )?;
        match self.want {
            Some(w) => write!(f, " want {w:#x}"),
            None => Ok(()),
        }
    }
}
