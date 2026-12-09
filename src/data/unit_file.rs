use core::num::NonZeroU16;

use crate::data::pager::pager::Handle;

///Flags
///Service
pub const FLAG_REMAIN_AFTER_EXIT: u8 = 1 << 0; // RemainAfterExit=
pub const FLAG_PRIVATE_TMP_U8: u8      = 1 << 1; // PrivateTmp=
pub const _FLAG_NO_NEW_PRIVILEGES: u8 = 1 << 2; // NoNewPrivileges=
// --- Multi-value fields (2 bits each) ---

// ProtectSystem= (bits 0..=1)
pub const PROTECT_SYSTEM_MASK: u16   = 0b0000_0000_0000_0011;
pub const PROTECT_SYSTEM_NO: u16     = 0b00 << 0; // ProtectSystem=no (default)
pub const PROTECT_SYSTEM_YES: u16    = 0b01 << 0; // ProtectSystem=yes (/usr, /boot read-only)
pub const PROTECT_SYSTEM_FULL: u16   = 0b10 << 0; // ProtectSystem=full (/usr, /boot, /etc read-only)
pub const PROTECT_SYSTEM_STRICT: u16 = 0b11 << 0; // ProtectSystem=strict (root FS read-only)

// ProtectHome= (bits 2..=3)
pub const PROTECT_HOME_MASK: u16     = 0b0000_0000_0000_1100;
pub const PROTECT_HOME_NO: u16       = 0b00 << 2; // ProtectHome=no (default)
pub const PROTECT_HOME_YES: u16      = 0b01 << 2; // ProtectHome=yes (/home, /root, /run/user hidden/inaccessible)
pub const PROTECT_HOME_RO: u16       = 0b10 << 2; // ProtectHome=read-only (/home, /root, /run/user read-only)
pub const PROTECT_HOME_TMPFS: u16    = 0b11 << 2; // ProtectHome=tmpfs (fresh tmpfs over home paths)

// --- Single-bit boolean switches (bits 4..=15) ---

pub const FLAG_PRIVATE_TMP: u16              = 1 << 4;  // PrivateTmp=
pub const FLAG_PRIVATE_NETWORK: u16          = 1 << 5;  // PrivateNetwork=
pub const FLAG_PRIVATE_PIDS: u16             = 1 << 6;  // PrivatePIDs=
pub const FLAG_PRIVATE_IPC: u16              = 1 << 7;  // PrivateIPC=
pub const FLAG_PRIVATE_USERS: u16            = 1 << 8;  // PrivateUsers=
pub const FLAG_PRIVATE_DEVICES: u16          = 1 << 9;  // PrivateDevices=
pub const FLAG_PRIVATE_MOUNTS: u16           = 1 << 10; // PrivateMounts=
pub const _FLAG_PROTECT_KERNEL_TUNABLES: u16  = 1 << 11; // ProtectKernelTunables=
pub const _FLAG_PROTECT_KERNEL_MODULES: u16   = 1 << 12; // ProtectKernelModules=
pub const _FLAG_PROTECT_KERNEL_LOGS: u16      = 1 << 13; // ProtectKernelLogs=
pub const _FLAG_PROTECT_CONTROL_GROUPS: u16   = 1 << 14; // ProtectControlGroups=
pub const FLAG_PROTECT_HOSTNAME: u16         = 1 << 15; // ProtectHostname=

///Socket
pub const FLAG_SOCKET_ACCEPT: u8 = 1 << 3; // Accept=

///Timer
pub const FLAG_TIMER_PERSISTENT: u8 = 1 << 0;  // Persistent=
pub const FLAG_TIMER_WAKE_SYSTEM: u8 = 1 << 1; // WakeSystem=

///Mount
pub const FLAG_MOUNT_LAZY_UNMOUNT: u8 = 1 << 0; // LazyUnmount=
pub const FLAG_MOUNT_FORCE_UNMOUNT: u8 = 1 << 1; // ForceUnmount=

///Automount
pub const FLAG_AUTOMOUNT_DIRECT: u8 = 1 << 0; // Direct mount behavior

///Swap
pub const FLAG_SWAP_DISCARD: u8 = 1 << 0; // Discard= (e.g., pages, blocks, all)

///Path
pub const FLAG_PATH_MAKE_DIRECTORY: u8 = 1 << 0; // MakeDirectory=

///Device
pub const FLAG_DEVICE_PRESENT: u8 = 1 << 0; // Present=

///Slice
pub const FLAG_SLICE_CLAMP_WEIGHTS: u8 = 1 << 0; // ClampWeights= (optional)

///Scope
pub const FLAG_SCOPE_KILL_ON_STOP: u8 = 1 << 0; // KillOnStop= (optional)

pub struct Unit {
    pub id: Option<Handle>,
    pub unit_section: UnitSection,
    pub install_section: InstallSection,
    pub kind: UnitKind,
}

pub struct UnitSection {
    pub after_handle: Option<Handle>,
    pub requires_handle: Option<Handle>,
    pub before_handle: Option<Handle>,
    pub wants_handle: Option<Handle>,
    pub in_degree: u16,
}

pub struct InstallSection {
    pub wanted_by_handle: Option<Handle>,
}

pub enum UnitKind {
    Service(ServiceSection),
    Target(TargetSection),
    Socket(SocketSection),
    Timer(TimerSection),
    Mount(MountSection),
    Automount(AutomountSection),
    Swap(SwapSection),
    Path(PathSection),
    Device(DeviceSection),
    Slice(SliceSection),
    Scope(ScopeSection),
}

pub struct ServiceSection {
    pub exec_start_handle: Handle,
    pub working_dir_handle: Option<Handle>,
    pub service_type: ServiceType,
    pub restart_policy: RestartPolicy,
    pub restart_sec: u16,
    pub uid: u32,
    pub gid: u32,
    pub flags: u8,

    // Namespace & Isolation Flags (e.g., PrivateTmp, PrivateNetwork, PrivatePIDs,
    // PrivateIPC, ProtectHostname, ProtectSystem, ProtectHome)
    pub isolation_flags: u16,

    // Single-Path / String Isolation Handles
    pub root_directory_handle: Option<Handle>,   // RootDirectory= (chroot / pivot_root)
    pub hostname_handle: Option<Handle>,         // Hostname= (UTS namespace)
    pub network_ns_path_handle: Option<Handle>,  // NetworkNamespacePath= (setns)

    // Multi-Path List Handles (start handle + count in PageHandles)
    pub bind_paths_handle: Option<Handle>,        // BindPaths=
    pub bind_ro_paths_handle: Option<Handle>,     // BindReadOnlyPaths=
    pub rw_paths_handle: Option<Handle>,          // ReadWritePaths=
    pub ro_paths_handle: Option<Handle>,          // ReadOnlyPaths=
    pub inaccessible_paths_handle: Option<Handle>,// InaccessiblePaths=
}

pub struct TargetSection {
    // Targets are weightless synchronization barriers; fields can be added here if needed.
}

pub struct SocketSection {
    pub listen_stream_handle: Option<Handle>,
    pub listen_datagram_handle: Option<Handle>,
    pub listen_fifo_handle: Option<Handle>,
    pub unit_handle: Option<Handle>,
    pub backlog: u16,
    pub socket_mode: u16,
    pub flags: u8,
}

pub struct TimerSection {
    pub on_boot_sec: u32,
    pub on_active_sec: u32,
    pub on_unit_active_sec: u32,
    pub unit_handle: Option<Handle>,
    pub flags: u8,
}

pub struct MountSection {
    pub what_handle: Handle,
    pub where_handle: Handle,
    pub fstype_handle: Option<Handle>,
    pub options_handle: Option<Handle>,
    pub mount_flags: u32,
    pub flags: u8,
}

pub struct AutomountSection {
    pub where_handle: Handle,
    pub unit_handle: Option<Handle>,
    pub timeout_idle_sec: u32,
    pub flags: u8,
}

pub struct SwapSection {
    pub what_handle: Handle,
    pub priority: i32,
    pub flags: u8,
}

pub struct PathSection {
    pub path_exists_handle: Option<Handle>,
    pub path_changed_handle: Option<Handle>,
    pub path_modified_handle: Option<Handle>,
    pub unit_handle: Option<Handle>,
    pub flags: u8,
}

pub struct DeviceSection {
    pub sysfs_path_handle: Option<Handle>,
    pub udev_tag_handle: Option<Handle>,
    pub flags: u8,
}

pub struct SliceSection {
    pub parent_slice_handle: Option<Handle>,
    pub cpu_weight: u16,
    pub memory_max_bytes: u64,
    pub io_weight: u16,
    pub flags: u8,
}

pub struct ScopeSection {
    pub slice_handle: Option<Handle>,
    pub pids_handle: Option<Handle>,
    pub pids_max: u32,
    pub flags: u8,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum _SocketKind {
    Stream = 0,
    Datagram = 1,
    Fifo = 2,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ServiceType {
    Simple = 0,
    Forking = 1,
    Oneshot = 2,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum RestartPolicy {
    No = 0,
    Always = 1,
    OnFailure = 2,
}

fn default_unit_section() -> UnitSection {
    UnitSection {
        after_handle: None,
        requires_handle: None,
        before_handle: None,
        wants_handle: None,
        in_degree: 0,
    }
}

pub fn default_service_unit() -> Unit {
    Unit {
        id: None,
        install_section: InstallSection { wanted_by_handle: None },
        unit_section: default_unit_section(),
        kind: UnitKind::Service(ServiceSection {
            exec_start_handle: Handle::new(NonZeroU16::new(1).unwrap()),
            working_dir_handle: None,
            service_type: ServiceType::Simple,
            restart_policy: RestartPolicy::No,
            restart_sec: 0,
            uid: 0,
            gid: 0,
            flags: 0,

            isolation_flags: 0,
            root_directory_handle: None,
            hostname_handle: None,
            network_ns_path_handle: None,
            bind_paths_handle: None,
            bind_ro_paths_handle: None,
            rw_paths_handle: None,
            inaccessible_paths_handle: None,
            ro_paths_handle: None,
        }),
    }
}

pub fn default_target_unit() -> Unit {
    Unit {
        id: None,
        install_section: InstallSection { wanted_by_handle: None },
        unit_section: default_unit_section(),
        kind: UnitKind::Target(TargetSection {}),
    }
}

pub fn default_socket_unit() -> Unit {
    Unit {
        id: None,
        install_section: InstallSection { wanted_by_handle: None },
        unit_section: default_unit_section(),
        kind: UnitKind::Socket(SocketSection {
            listen_stream_handle: None,
            listen_datagram_handle: None,
            listen_fifo_handle: None,
            unit_handle: None,
            backlog: 0,
            socket_mode: 0,
            flags: 0,
        }),
    }
}

pub fn default_timer_unit() -> Unit {
    Unit {
        id: None,
        install_section: InstallSection { wanted_by_handle: None },
        unit_section: default_unit_section(),
        kind: UnitKind::Timer(TimerSection {
            on_boot_sec: 0,
            on_active_sec: 0,
            on_unit_active_sec: 0,
            unit_handle: None,
            flags: 0,
        }),
    }
}

pub fn default_mount_unit() -> Unit {
    Unit {
        id: None,
        install_section: InstallSection { wanted_by_handle: None },
        unit_section: default_unit_section(),
        kind: UnitKind::Mount(MountSection {
            what_handle: Handle::new(NonZeroU16::new(1).unwrap()),
            where_handle: Handle::new(NonZeroU16::new(1).unwrap()),
            fstype_handle: None,
            options_handle: None,
            mount_flags: 0,
            flags: 0,
        }),
    }
}

pub fn default_automount_unit() -> Unit {
    Unit {
        id: None,
        install_section: InstallSection { wanted_by_handle: None },
        unit_section: default_unit_section(),
        kind: UnitKind::Automount(AutomountSection {
            where_handle: Handle::new(NonZeroU16::new(1).unwrap()),
            unit_handle: None,
            timeout_idle_sec: 0,
            flags: 0,
        }),
    }
}

pub fn default_swap_unit() -> Unit {
    Unit {
        id: None,
        install_section: InstallSection { wanted_by_handle: None },
        unit_section: default_unit_section(),
        kind: UnitKind::Swap(SwapSection {
            what_handle: Handle::new(NonZeroU16::new(1).unwrap()),
            priority: 0,
            flags: 0,
        }),
    }
}

pub fn default_path_unit() -> Unit {
    Unit {
        id: None,
        install_section: InstallSection { wanted_by_handle: None },
        unit_section: default_unit_section(),
        kind: UnitKind::Path(PathSection {
            path_exists_handle: None,
            path_changed_handle: None,
            path_modified_handle: None,
            unit_handle: None,
            flags: 0,
        }),
    }
}

pub fn default_device_unit() -> Unit {
    Unit {
        id: None,
        install_section: InstallSection { wanted_by_handle: None },
        unit_section: default_unit_section(),
        kind: UnitKind::Device(DeviceSection {
            sysfs_path_handle: None,
            udev_tag_handle: None,
            flags: 0,
        }),
    }
}

pub fn default_slice_unit() -> Unit {
    Unit {
        id: None,
        install_section: InstallSection { wanted_by_handle: None },
        unit_section: default_unit_section(),
        kind: UnitKind::Slice(SliceSection {
            parent_slice_handle: None,
            cpu_weight: 0,
            memory_max_bytes: 0,
            io_weight: 0,
            flags: 0,
        }),
    }
}

pub fn default_scope_unit() -> Unit {
    Unit {
        id: None,
        install_section: InstallSection { wanted_by_handle: None },
        unit_section: default_unit_section(),
        kind: UnitKind::Scope(ScopeSection {
            slice_handle: None,
            pids_handle: None,
            pids_max: 0,
            flags: 0,
        }),
    }
}