#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PType {
    PtNull,
    PtLoad,
    PtDynamic,
    PtInterp,
    PtNote,
    PtShlib,
    PtPhdr,
    PtTls,
    PtNum,
    PtSceRela,
    PtSceDynlibdata,
    PtSceProcparam,
    PtSceModuleParam,
    PtSceRelro,
    PtGnuEhFrame,
    PtGnuStack,
    PtGnuRelro,
    PtSceComment,
    PtSceLibversion,
    PtSunwbss,
    PtSunwstack,
    Other(u32),
}

impl PType {
    pub fn from_raw(value: u32) -> Self {
        match value {
            0x00000000 => Self::PtNull,
            0x00000001 => Self::PtLoad,
            0x00000002 => Self::PtDynamic,
            0x00000003 => Self::PtInterp,
            0x00000004 => Self::PtNote,
            0x00000005 => Self::PtShlib,
            0x00000006 => Self::PtPhdr,
            0x00000007 => Self::PtTls,
            0x00000008 => Self::PtNum,
            0x60000000 => Self::PtSceRela,
            0x61000000 => Self::PtSceDynlibdata,
            0x61000001 => Self::PtSceProcparam,
            0x61000002 => Self::PtSceModuleParam,
            0x61000010 => Self::PtSceRelro,
            0x6474E550 => Self::PtGnuEhFrame,
            0x6474E551 => Self::PtGnuStack,
            0x6474E552 => Self::PtGnuRelro,
            0x6FFFFF00 => Self::PtSceComment,
            0x6FFFFF01 => Self::PtSceLibversion,
            0x6FFFFFFA => Self::PtSunwbss,
            0x6FFFFFFB => Self::PtSunwstack,
            other => Self::Other(other),
        }
    }
}
