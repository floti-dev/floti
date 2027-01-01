//! The pages of the models' mapped weights. A model that has nothing to do does
//! without them: they stay in the system's cache while there is room, and come
//! back from there when they are read.

/// Where those of one model are.
pub struct Pages(Vec<(usize, usize)>);

/// Tells whose they are, as the models are loaded one after the other.
#[derive(Default)]
pub struct Seen(Vec<(usize, usize)>);

impl Seen {
    /// Those of every file of weights that was mapped since the last call, and
    /// takes them out of this program's memory: loading has read them.
    pub fn new_ones(&mut self) -> Pages {
        let mut found = system::mapped();
        found.retain(|region| !self.0.contains(region));
        self.0.extend(&found);
        let pages = Pages(found);
        pages.let_go();
        pages
    }
}

impl Pages {
    /// Takes them out of this program's memory.
    pub fn let_go(&self) {
        for &(start, size) in &self.0 {
            system::let_go(start, size);
        }
    }
}

#[cfg(windows)]
mod system {
    use windows_sys::Win32::System::Memory::{
        MEM_COMMIT, MEM_MAPPED, MEMORY_BASIC_INFORMATION, VirtualQuery, VirtualUnlock,
    };
    use windows_sys::Win32::System::ProcessStatus::K32GetMappedFileNameW;
    use windows_sys::Win32::System::Threading::GetCurrentProcess;

    pub fn mapped() -> Vec<(usize, usize)> {
        let ends: Vec<u16> = ".weights".encode_utf16().collect();
        let mut found = Vec::new();
        let (mut at, mut name) = (0_usize, [0_u16; 1024]);
        let mut told = MEMORY_BASIC_INFORMATION::default();
        // SAFETY: it writes to `told`, whose size it is given, and looks up any address.
        while unsafe { VirtualQuery(at as *const _, &raw mut told, size_of_val(&told)) } != 0 {
            let start = told.BaseAddress as usize;
            if told.Type == MEM_MAPPED && told.State == MEM_COMMIT {
                // SAFETY: it writes at most as many letters as there is room for.
                let length = unsafe {
                    K32GetMappedFileNameW(
                        GetCurrentProcess(),
                        told.BaseAddress,
                        name.as_mut_ptr(),
                        name.len() as u32,
                    )
                };
                if name[..length as usize].ends_with(&ends) {
                    found.push((start, told.RegionSize));
                }
            }
            at = start + told.RegionSize;
        }
        found
    }

    pub fn let_go(start: usize, size: usize) {
        // Pages that are not locked leave the memory of the program, and it says that it failed.
        // SAFETY: that changes nothing in them, and takes any address.
        unsafe { VirtualUnlock(start as *const _, size) };
    }
}

/// These systems take back mapped pages themselves when memory is short.
#[cfg(not(windows))]
mod system {
    pub fn mapped() -> Vec<(usize, usize)> {
        Vec::new()
    }

    pub fn let_go(_: usize, _: usize) {}
}
