pub mod device;
pub mod discovery;
#[rustfmt::skip]
pub mod discovery_defs;
pub mod error;
pub mod fw;
#[rustfmt::skip]
pub mod fw_defs;
pub mod iface;
pub mod le;
pub mod mem;
pub mod platform;
pub mod pm4;
#[rustfmt::skip]
pub mod pm4_defs;
#[rustfmt::skip]
pub mod pm4_fields;
#[rustfmt::skip]
pub mod pm4_gcr_defs;
pub mod props;
pub mod vm;
#[rustfmt::skip]
pub mod vm_defs;
pub mod wire;

pub mod dcn {
    pub mod v4_1_0;
    #[rustfmt::skip]
    pub mod v4_1_0_regs;
}

pub mod gc {
    pub mod v12_0;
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

pub mod gmc {
    #[rustfmt::skip]
    pub mod gfxhub_v12_0_regs;
    #[rustfmt::skip]
    pub mod mmhub_v4_1_0_regs;
    pub mod v12_0;
}

pub mod ih {
    pub mod v7_0;
    #[rustfmt::skip]
    pub mod v7_0_regs;
}

pub mod mes {
    pub mod v12_0;
    #[rustfmt::skip]
    pub mod v12_api_defs;
}

pub mod nbif {
    pub mod v6_3_1;
    #[rustfmt::skip]
    pub mod v6_3_1_regs;
}

pub mod psp {
    #[rustfmt::skip]
    pub mod gfx_if_defs;
    pub mod v14_0;
    #[rustfmt::skip]
    pub mod v14_0_regs;
}

pub mod smu {
    pub mod v14_0_2;
    #[rustfmt::skip]
    pub mod v14_0_2_defs;
}

#[cfg(any(test, feature = "mock"))]
pub mod mock;
#[cfg(test)]
mod tests;
