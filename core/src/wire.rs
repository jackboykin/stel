use super::error::{Error, ErrorKind};
use super::iface::Engine;

pub const ABI_MAJOR: i32 = 3;
pub const ABI_MINOR: i32 = 2;

pub const INFO: u32 = 0;
pub const ALLOC: u32 = 1;
pub const MEMORY: u32 = 2;
pub const QUEUE_CREATE: u32 = 3;
pub const QUEUE_DESTROY: u32 = 4;
pub const SUBMIT: u32 = 5;
pub const WAIT: u32 = 6;
pub const FLUSH_HDP: u32 = 7;
pub const SYNC_FILE: u32 = 8;
pub const LEDGER: u32 = 9;
pub const CALLS: u32 = 10;

pub const WHAT_BYTES: usize = 64;

#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WireError {
    pub kind: u32,
    pub has_want: u32,
    pub at: u64,
    pub read: u64,
    pub want: u64,
    pub what: [u8; WHAT_BYTES],
}

const KINDS: [ErrorKind; 30] = [
    ErrorKind::InvalidArgument,
    ErrorKind::UnsupportedHardware,
    ErrorKind::DiscoveryInvalid,
    ErrorKind::DiscoveryChecksum,
    ErrorKind::VbiosInvalid,
    ErrorKind::AuxFailed,
    ErrorKind::SinkInvalid,
    ErrorKind::FirmwareMissing,
    ErrorKind::FirmwareMalformed,
    ErrorKind::OutOfVram,
    ErrorKind::OutOfMemory,
    ErrorKind::AddressSpaceFull,
    ErrorKind::MappingConflict,
    ErrorKind::PspTimeout,
    ErrorKind::PspFailed,
    ErrorKind::SmuTimeout,
    ErrorKind::SmuFailed,
    ErrorKind::ResetFailed,
    ErrorKind::GmcTimeout,
    ErrorKind::GcTimeout,
    ErrorKind::MesTimeout,
    ErrorKind::MesFailed,
    ErrorKind::QueueTimeout,
    ErrorKind::QueueFull,
    ErrorKind::PlatformIo,
    ErrorKind::Unsupported,
    ErrorKind::PasidsExhausted,
    ErrorKind::DisplayTimeout,
    ErrorKind::LinkFailed,
    ErrorKind::Lost,
];

impl WireError {
    pub fn new(e: Error) -> Self {
        let mut what = [0; WHAT_BYTES];
        let mut len = e.what.len().min(WHAT_BYTES);
        while !e.what.is_char_boundary(len) {
            len -= 1;
        }
        for (to, &from) in what.iter_mut().zip(e.what.as_bytes()).take(len) {
            *to = from;
        }
        Self {
            kind: e.kind as u32 + 1,
            has_want: e.want.is_some() as u32,
            at: e.at,
            read: e.read,
            want: e.want.unwrap_or(0),
            what,
        }
    }

    /// A kind is sent one past its number, so an error as the caller sent
    /// it, zeros, is none.
    pub fn kind(&self) -> Option<ErrorKind> {
        let i = self.kind.checked_sub(1)?;
        KINDS.get(i as usize).copied()
    }

    pub fn what(&self) -> &str {
        let len = self.what.iter().position(|&b| b == 0).unwrap_or(WHAT_BYTES);
        core::str::from_utf8(&self.what[..len]).unwrap_or("check name not utf-8")
    }
}

/// What every record holds besides its inputs: outputs and padding. The
/// caller sends these as zero, and the host refuses a record that does not,
/// so no field can come to carry meaning by accident.
pub trait Record {
    fn unfilled(&self) -> impl Iterator<Item = (&'static str, u64)>;

    fn check_unfilled(&self) -> Result<(), Error> {
        match self.unfilled().find(|&(_, v)| v != 0) {
            Some((what, v)) => Err(ErrorKind::InvalidArgument.at(what, 0u8, v)),
            None => Ok(()),
        }
    }
}

impl WireError {
    fn any(&self) -> u64 {
        let words = [
            self.kind as u64,
            self.has_want as u64,
            self.at,
            self.read,
            self.want,
        ];
        words.iter().fold(0, |a, w| a | w) | self.what.iter().fold(0, |a, &b| a | b as u64)
    }
}

impl Placement {
    fn unfilled_out(&self) -> [(&'static str, u64); 5] {
        [
            ("placement handle", self.handle as u64),
            ("placement flags", self.flags as u64),
            ("placement va", self.va),
            ("placement bytes", self.bytes),
            ("placement map offset", self.map_offset),
        ]
    }
}

/// The card's properties, free vram and host memory budget. `props` is the
/// caller's buffer of `props_bytes` bytes for a `DeviceProps` (may be 0 when
/// `props == 0` to query only `free_vram`, `host_bytes` and `props_bytes`).
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct Info {
    pub props_bytes: u32,
    pub pad: u32,
    pub props: u64,
    pub free_vram: u64,
    pub host_bytes: u64,
    pub err: WireError,
}

impl Record for Info {
    fn unfilled(&self) -> impl Iterator<Item = (&'static str, u64)> {
        [
            ("info pad", self.pad as u64),
            ("info free vram", self.free_vram),
            ("info host bytes", self.host_bytes),
            ("info error", self.err.any()),
        ]
        .into_iter()
    }
}

/// With a null buffer and zero length, return the required word count.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct ReadLedger {
    pub words: u64,
    pub len: u32,
    pub pad: u32,
    pub err: WireError,
}

impl Record for ReadLedger {
    fn unfilled(&self) -> impl Iterator<Item = (&'static str, u64)> {
        [
            ("ledger pad", self.pad as u64),
            ("ledger error", self.err.any()),
        ]
        .into_iter()
    }
}

pub const ALLOC_CONTIGUOUS: u32 = 1;
/// The gpu reaches the memory around its l2 (`Interface::alloc`).
pub const ALLOC_UNCACHED: u32 = 2;
/// The memory is the host's, reached by bus address (`Blocks::Host`).
pub const ALLOC_HOST: u32 = 4;
pub const ALLOC_FLAGS: u32 = ALLOC_CONTIGUOUS | ALLOC_UNCACHED | ALLOC_HOST;

/// `Placement::flags`: host memory, not vram.
pub const MEMORY_HOST: u32 = 1;
/// `Placement::flags`: neither the gpu nor the cpu may write it.
pub const MEMORY_READ_ONLY: u32 = 2;

/// Where an allocation is: its handle, flags, gpu address, size and the offset at
/// which mapping the device file shows it to the cpu.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct Placement {
    pub handle: u32,
    pub flags: u32,
    pub va: u64,
    pub bytes: u64,
    pub map_offset: u64,
}

/// In: `bytes` and `flags`. Out: the placement.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct Alloc {
    pub bytes: u64,
    pub flags: u32,
    pub pad: u32,
    pub out: Placement,
    pub err: WireError,
}

impl Record for Alloc {
    fn unfilled(&self) -> impl Iterator<Item = (&'static str, u64)> {
        let o = self.out.unfilled_out();
        [
            ("alloc pad", self.pad as u64),
            ("alloc error", self.err.any()),
        ]
        .into_iter()
        .chain(o)
    }
}

/// In: `at.handle`, a handle this open holds, made here or accepted from
/// another process. Out: the rest of its placement in this open.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct Memory {
    pub at: Placement,
    pub err: WireError,
}

impl Record for Memory {
    fn unfilled(&self) -> impl Iterator<Item = (&'static str, u64)> {
        let [_, rest @ ..] = self.at.unfilled_out();
        rest.into_iter().chain([("memory error", self.err.any())])
    }
}

/// An engine's number in a `QueueCreate`.
pub const fn engine_number(engine: Engine) -> u32 {
    match engine {
        Engine::Graphics => 0,
        Engine::Video => 1,
        Engine::Compute => 2,
    }
}

/// In: `engine`, an engine's number. Out: a new queue on it. Its creator may
/// map one 4 KiB page read-only at `fence_offset` to read the 64-bit fence
/// word at byte 0; nothing else of the queue is mapped into the process.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct QueueCreate {
    pub id: u32,
    pub engine: u32,
    pub fence_offset: u64,
    pub err: WireError,
}

impl QueueCreate {
    pub fn engine(&self) -> Result<Engine, Error> {
        let numbered = |&e: &Engine| engine_number(e) == self.engine;
        let engine = [Engine::Graphics, Engine::Video, Engine::Compute]
            .into_iter()
            .find(numbered);
        engine.ok_or(ErrorKind::InvalidArgument.at("queue engine", 0u8, self.engine))
    }
}

impl Record for QueueCreate {
    fn unfilled(&self) -> impl Iterator<Item = (&'static str, u64)> {
        [
            ("queue create id", self.id as u64),
            ("queue create fence offset", self.fence_offset),
            ("queue create error", self.err.any()),
        ]
        .into_iter()
    }
}

/// In: `id`.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct QueueDestroy {
    pub id: u32,
    pub pad: u32,
    pub err: WireError,
}

impl Record for QueueDestroy {
    fn unfilled(&self) -> impl Iterator<Item = (&'static str, u64)> {
        [
            ("queue destroy pad", self.pad as u64),
            ("queue destroy error", self.err.any()),
        ]
        .into_iter()
    }
}

#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WireIb {
    pub va: u64,
    pub dwords: u32,
    pub pad: u32,
}

/// In: `id`, `count`, user pointer `ibs` to `count` `WireIb` entries (may be 0
/// when `count == 0`). Out: `seq`, the submission's fence sequence number.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct Submit {
    pub id: u32,
    pub count: u32,
    pub ibs: u64,
    pub seq: u64,
    pub err: WireError,
}

impl Record for Submit {
    fn unfilled(&self) -> impl Iterator<Item = (&'static str, u64)> {
        [("submit seq", self.seq), ("submit error", self.err.any())].into_iter()
    }
}

/// In: `id`, `value`, a number a submit returned, `timeout_ns`. Out:
/// `reached`, nonzero if the fence word reached `value` in time.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct Wait {
    pub id: u32,
    pub reached: u32,
    pub value: u64,
    pub timeout_ns: u64,
    pub err: WireError,
}

impl Record for Wait {
    fn unfilled(&self) -> impl Iterator<Item = (&'static str, u64)> {
        [
            ("wait reached", self.reached as u64),
            ("wait error", self.err.any()),
        ]
        .into_iter()
    }
}

#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct FlushHdp {
    pub err: WireError,
}

impl Record for FlushHdp {
    fn unfilled(&self) -> impl Iterator<Item = (&'static str, u64)> {
        [("flush hdp error", self.err.any())].into_iter()
    }
}

/// In: `id`, and `seq`, a number `SUBMIT` returned on that queue (or 0).
/// Out: `fd`, a sync file that signals once the queue's fence word reaches
/// `seq`, or with an error once the card faults, resets or goes, or the
/// queue is destroyed. A number not yet submitted is refused: nothing would
/// reach it, and a sync file must signal. Like the word, the file speaks
/// only for the process's own work.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct SyncFile {
    pub id: u32,
    pub fd: u32,
    pub seq: u64,
    pub err: WireError,
}

impl Record for SyncFile {
    fn unfilled(&self) -> impl Iterator<Item = (&'static str, u64)> {
        [
            ("sync file fd", self.fd as u64),
            ("sync file error", self.err.any()),
        ]
        .into_iter()
    }
}

const _: () = {
    assert!(size_of::<WireError>() == 96);
    assert!(size_of::<Info>() == 128);
    assert!(size_of::<Placement>() == 32);
    assert!(size_of::<Alloc>() == 144);
    assert!(size_of::<Memory>() == 128);
    assert!(size_of::<QueueCreate>() == 112);
    assert!(size_of::<QueueDestroy>() == 104);
    assert!(size_of::<WireIb>() == 16);
    assert!(size_of::<Submit>() == 120);
    assert!(size_of::<Wait>() == 120);
    assert!(size_of::<FlushHdp>() == 96);
    assert!(size_of::<SyncFile>() == 112);
};

pub const fn record_bytes(call: u32) -> usize {
    match call {
        INFO => size_of::<Info>(),
        ALLOC => size_of::<Alloc>(),
        MEMORY => size_of::<Memory>(),
        QUEUE_CREATE => size_of::<QueueCreate>(),
        QUEUE_DESTROY => size_of::<QueueDestroy>(),
        SUBMIT => size_of::<Submit>(),
        WAIT => size_of::<Wait>(),
        FLUSH_HDP => size_of::<FlushHdp>(),
        SYNC_FILE => size_of::<SyncFile>(),
        LEDGER => size_of::<ReadLedger>(),
        _ => 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_kind_is_coded_by_its_index() {
        assert_eq!(KINDS.len(), ErrorKind::Lost as usize + 1);
        for (i, k) in KINDS.iter().enumerate() {
            assert_eq!(*k as usize, i);
            let sent = WireError::new(k.at("", 0u8, 0u8));
            assert_eq!(sent.kind(), Some(*k));
            assert_eq!(WireError { kind: 0, ..sent }.kind(), None);
        }
    }

    #[test]
    fn a_long_name_is_cut_at_a_character_boundary() {
        let name = "aéééééééééééééééééééééééééééééééé";
        let e = WireError::new(ErrorKind::QueueFull.at(name, 1u8, 2u8).want(3u8));
        assert_eq!(e.kind(), Some(ErrorKind::QueueFull));
        assert_eq!(e.what(), &name[..63]);
        assert_eq!((e.at, e.read, e.has_want, e.want), (1, 2, 1, 3));
    }
}
