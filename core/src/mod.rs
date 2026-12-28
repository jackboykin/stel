pub mod bits;
pub mod bus;
pub mod card;
pub mod device;
pub mod discovery;
pub mod edid;
#[rustfmt::skip]
pub mod discovery_defs;
pub mod error;
pub mod fw;
#[rustfmt::skip]
pub mod fw_defs;
pub mod iface;
pub(crate) mod le;
pub mod ledger;
pub mod list;
#[cfg(any(test, feature = "mock"))]
pub mod local;
pub mod mem;
pub mod platform;
pub mod pm4;
#[rustfmt::skip]
pub mod pm4_defs;
#[rustfmt::skip]
pub mod pm4_fields;
#[rustfmt::skip]
pub(crate) mod pm4_gcr_defs;
pub mod props;
pub mod reg;
pub mod state;
pub mod step;
pub mod sync;
pub(crate) mod vbios;
#[rustfmt::skip]
pub(crate) mod vbios_defs;
pub mod vm;
#[rustfmt::skip]
pub(crate) mod vm_defs;
pub mod wire;

pub mod dp {
    pub mod aux;
    pub mod caps;
    pub mod edid;
    pub mod train;
    pub mod wire;
}

pub(crate) mod dcn {
    #[rustfmt::skip]
    pub(crate) mod micro_defs;
    pub(crate) mod v4_1_0;
    pub(crate) mod v4_1_0_link;
    pub(crate) mod v4_1_0_micro;
    #[rustfmt::skip]
    pub(crate) mod v4_1_0_regs;
}

pub mod gc {
    pub(crate) mod v12_0;
    pub mod v12_0_cb;
    #[rustfmt::skip]
    pub mod v12_0_cb_defs;
    pub mod v12_0_db;
    pub mod v12_0_rsrc;
    #[rustfmt::skip]
    pub mod v12_0_rsrc_defs;
    pub mod v12_0_surface;
    #[cfg(test)]
    #[rustfmt::skip]
    pub mod v12_0_surface_cases;
    #[rustfmt::skip]
    pub mod v12_0_regs;
}

pub(crate) mod gmc {
    #[rustfmt::skip]
    pub(crate) mod gfxhub_v12_0_regs;
    #[rustfmt::skip]
    pub(crate) mod mmhub_v4_1_0_regs;
    pub(crate) mod v12_0;
}

pub mod ih {
    pub mod v7_0;
    #[rustfmt::skip]
    pub(crate) mod v7_0_regs;
}

pub mod mes {
    pub(crate) mod v12_0;
    #[rustfmt::skip]
    pub mod v12_api_defs;
}

pub(crate) mod nbif {
    pub(crate) mod v6_3_1;
    #[rustfmt::skip]
    pub(crate) mod v6_3_1_regs;
}

pub(crate) mod psp {
    #[rustfmt::skip]
    pub(crate) mod gfx_if_defs;
    pub(crate) mod v14_0;
    #[rustfmt::skip]
    pub(crate) mod v14_0_regs;
}

pub(crate) mod smu {
    pub(crate) mod v14_0_2;
    #[rustfmt::skip]
    pub(crate) mod v14_0_2_defs;
}

pub mod vcn {
    pub mod messages;
    #[rustfmt::skip]
    pub mod messages_defs;
    pub(crate) mod v5_0_0;
    #[rustfmt::skip]
    pub(crate) mod v5_0_0_regs;
}

pub(crate) mod smuio {
    #[rustfmt::skip]
    pub(crate) mod v14_0_2_regs;
}

#[cfg(test)]
mod faults;
#[cfg(any(test, feature = "mock"))]
pub mod mock;
#[cfg(test)]
mod schedule;
#[cfg(test)]
mod seams;
#[cfg(test)]
mod sense;
#[cfg(test)]
mod shared;
#[cfg(test)]
mod tests;
