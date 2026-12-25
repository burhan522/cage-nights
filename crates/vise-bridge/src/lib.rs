//! Cross-mod bridge for native PengVIn ABI v1 `.so` mods that plug into the VISE host (`libvise.so`
//! on the `mods` branch).
//!
//! Uses PengVIn's `host.events()` bus during `register()` so registration works regardless of
//! whether `vise` or the child mod initialized first (and `mod.toml` declares `requires = ["vise"]`).
//! Because `ViseClient::attach` emits immediately and re-emits on every `vise:ready`, the VISE host
//! treats duplicate registration events idempotently.

use std::ffi::c_void;
use std::path::Path;
use std::sync::{Arc, Mutex};

use pengvin_mod::events::{EVENT_EXCLUDE_SELF, Events};
use pengvin_mod::{Host, LogLevel, NativeMod, Utf8};

pub const TOPIC_READY: &str = "vise:ready";
pub const TOPIC_REGISTER_PLUGIN: &str = "vise:register_plugin";
pub const TOPIC_REGISTER_SCRIPTS: &str = "vise:register_scripts";
pub const TOPIC_REGISTER_VFS: &str = "vise:register_vfs";

/// Function pointer type matching `vise_plugin_entry_fn` in `sdk/include/vise.h`.
pub type ViseInitFn = unsafe extern "C" fn(*const c_void, *mut c_void) -> i32;
/// Function pointer type matching `vise_plugin_shutdown_fn` in `sdk/include/vise.h`.
pub type ViseShutdownFn = unsafe extern "C" fn(*const c_void);
/// Function pointer type matching `shvi_plugin_load_fn` in `sdk/compat/shvi/shvi.h`.
pub type ShviLoadFn = unsafe extern "C" fn(*const c_void) -> i32;
/// Function pointer type matching `shvi_plugin_unload_fn` in `sdk/compat/shvi/shvi.h`.
pub type ShviUnloadFn = unsafe extern "C" fn();
/// Function pointer type matching `vise_vh_bind_fn` in `sdk/compat/vicehook/dispatch.h`
/// (`vise_vh_shim_bind` of `vicehook_shim.cpp`).
pub type ViceHookBindFn = unsafe extern "C" fn(*const c_void) -> i32;
/// Function pointer type matching `vise_vh_module_fn` in `sdk/compat/vicehook/dispatch.h`: what a
/// ViceHook plugin's `DllMain` does on `DLL_PROCESS_ATTACH` / `DLL_PROCESS_DETACH`.
pub type ViceHookModuleFn = unsafe extern "C" fn(*mut c_void);
/// Function pointer type matching `vise_vh_on_load_entry_fn` (a plugin's `ViceHookOnLoad`).
pub type ViceHookOnLoadFn = unsafe extern "C" fn();

/// Entry points of a ViceHook plugin built as a `.so` with `sdk/compat/vicehook/vicehook_shim.cpp`.
#[derive(Clone, Copy, Debug)]
pub struct ViceHookEntries {
    pub bind: ViceHookBindFn,
    pub attach: ViceHookModuleFn,
    pub detach: Option<ViceHookModuleFn>,
    pub on_load: Option<ViceHookOnLoadFn>,
}

/// Registration descriptor for a native `.so` mod attaching to the VISE host.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ViseRegistration {
    pub name: String,
    pub mod_dir: String,
    pub init_fn: usize,
    pub shutdown_fn: usize,
    pub shvi_load_fn: usize,
    pub shvi_unload_fn: usize,
    pub vicehook_bind_fn: usize,
    pub vicehook_attach_fn: usize,
    pub vicehook_detach_fn: usize,
    pub vicehook_on_load_fn: usize,
    pub scripts_dir: Option<String>,
    pub vfs_dir: Option<String>,
}

struct ClientInner {
    events: Events,
    reg: ViseRegistration,
}

impl ClientInner {
    fn emit_registrations(&self) {
        if self.reg.init_fn != 0 {
            let payload = serde_json::json!({
                "name": self.reg.name,
                "dir": self.reg.mod_dir,
                "init": format!("{:#x}", self.reg.init_fn),
                "shutdown": format!("{:#x}", self.reg.shutdown_fn),
            })
            .to_string();
            let _ = self
                .events
                .emit(TOPIC_REGISTER_PLUGIN, &payload, EVENT_EXCLUDE_SELF);
        } else if self.reg.shvi_load_fn != 0 {
            let payload = serde_json::json!({
                "name": self.reg.name,
                "dir": self.reg.mod_dir,
                "shvi_load": format!("{:#x}", self.reg.shvi_load_fn),
                "shvi_unload": format!("{:#x}", self.reg.shvi_unload_fn),
            })
            .to_string();
            let _ = self
                .events
                .emit(TOPIC_REGISTER_PLUGIN, &payload, EVENT_EXCLUDE_SELF);
        } else if self.reg.vicehook_bind_fn != 0 && self.reg.vicehook_attach_fn != 0 {
            let payload = serde_json::json!({
                "name": self.reg.name,
                "dir": self.reg.mod_dir,
                "vicehook_bind": format!("{:#x}", self.reg.vicehook_bind_fn),
                "vicehook_attach": format!("{:#x}", self.reg.vicehook_attach_fn),
                "vicehook_detach": format!("{:#x}", self.reg.vicehook_detach_fn),
                "vicehook_on_load": format!("{:#x}", self.reg.vicehook_on_load_fn),
            })
            .to_string();
            let _ = self
                .events
                .emit(TOPIC_REGISTER_PLUGIN, &payload, EVENT_EXCLUDE_SELF);
        }
        if let Some(scripts) = &self.reg.scripts_dir {
            let payload = serde_json::json!({
                "name": self.reg.name,
                "dir": scripts,
            })
            .to_string();
            let _ = self
                .events
                .emit(TOPIC_REGISTER_SCRIPTS, &payload, EVENT_EXCLUDE_SELF);
        }
        if let Some(vfs) = &self.reg.vfs_dir {
            let payload = serde_json::json!({
                "name": self.reg.name,
                "dir": vfs,
            })
            .to_string();
            let _ = self
                .events
                .emit(TOPIC_REGISTER_VFS, &payload, EVENT_EXCLUDE_SELF);
        }
    }
}

/// Active subscription handle kept alive until [`ViseClient::detach`] or [`Drop`].
///
/// The callback state lives behind a heap-allocated [`Arc`], so moving `ViseClient` (or a struct
/// containing it) after [`ViseClient::attach`] keeps the callback pointer valid, and [`Drop`]
/// always unsubscribes before the allocation is freed.
pub struct ViseClient {
    inner: Arc<ClientInner>,
    ready_sub: Mutex<Option<u64>>,
}

impl ViseClient {
    pub fn new(host: Host, reg: ViseRegistration) -> Self {
        Self::from_events(host.events(), reg)
    }

    pub fn from_events(events: Events, reg: ViseRegistration) -> Self {
        Self {
            inner: Arc::new(ClientInner { events, reg }),
            ready_sub: Mutex::new(None),
        }
    }

    pub fn registration(&self) -> &ViseRegistration {
        &self.inner.reg
    }

    /// Registers with `libvise.so` immediately and subscribes (once) to re-emit whenever
    /// `vise:ready` fires.
    ///
    /// When both `vise` and the child mod are loaded during startup, VISE receives the initial
    /// registration and a re-emission on `vise:ready`; the VISE host deduplicates registrations
    /// idempotently by `(name, dir)` / entry pointer. Calling `attach` more than once re-emits
    /// registrations without leaking a duplicate subscription handle.
    pub fn attach(&self) {
        {
            let mut slot = self.ready_sub.lock().unwrap_or_else(|e| e.into_inner());
            if slot.is_none() {
                let user = Arc::as_ptr(&self.inner) as usize;
                if let Some(handle) = self
                    .inner
                    .events
                    .subscribe(TOPIC_READY, on_vise_ready, user)
                {
                    *slot = Some(handle);
                }
            }
        }
        self.emit_registrations();
    }

    pub fn emit_registrations(&self) {
        self.inner.emit_registrations();
    }

    pub fn detach(&self) {
        let handle = self
            .ready_sub
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .take();
        if let Some(handle) = handle {
            let _ = self.inner.events.unsubscribe(handle);
        }
    }
}

impl Drop for ViseClient {
    fn drop(&mut self) {
        self.detach();
    }
}

unsafe extern "C" fn on_vise_ready(user: usize, _name: Utf8, _payload: Utf8) {
    if user == 0 {
        return;
    }
    let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        // SAFETY: `user` is `Arc::as_ptr(&self.inner)` for a live `ViseClient`. The `Arc` keeps
        // `ClientInner` at a stable heap address across moves of `ViseClient`, and `Drop` calls
        // `detach()` to unsubscribe before `self.inner` is dropped.
        let inner = unsafe { &*(user as *const ClientInner) };
        inner.emit_registrations();
    }));
}

fn resolve_subdir_in(base: &str, subdir: &str) -> Option<String> {
    if base.is_empty() {
        return None;
    }
    let candidate = Path::new(base).join(subdir);
    candidate
        .is_dir()
        .then(|| candidate.to_string_lossy().into_owned())
}

/// Resolves an optional subdirectory relative to `host.mod_dir()`, returning its path string if it
/// exists on disk.
pub fn resolve_subdir(host: Host, subdir: &str) -> Option<String> {
    resolve_subdir_in(host.mod_dir(), subdir)
}

/// Ready-to-use `NativeMod` wrapper for any mod combining an optional VISE C/C++/Rust plugin,
/// optional Luau `scripts/` directory, and optional `vfs/` directory.
pub struct ViseBridgeMod {
    host: Host,
    client: ViseClient,
}

impl ViseBridgeMod {
    pub fn build(
        host: Host,
        name: &str,
        init_fn: Option<ViseInitFn>,
        shutdown_fn: Option<ViseShutdownFn>,
        scripts_subdir: Option<&str>,
        vfs_subdir: Option<&str>,
    ) -> Self {
        let scripts_dir = scripts_subdir.and_then(|s| resolve_subdir(host, s));
        let vfs_dir = vfs_subdir.and_then(|s| resolve_subdir(host, s));
        let reg = ViseRegistration {
            name: name.to_owned(),
            mod_dir: host.mod_dir().to_owned(),
            init_fn: init_fn.map_or(0, |f| f as usize),
            shutdown_fn: shutdown_fn.map_or(0, |f| f as usize),
            scripts_dir,
            vfs_dir,
            ..Default::default()
        };
        Self {
            host,
            client: ViseClient::new(host, reg),
        }
    }

    pub fn build_shvi(
        host: Host,
        name: &str,
        load_fn: Option<ShviLoadFn>,
        unload_fn: Option<ShviUnloadFn>,
        scripts_subdir: Option<&str>,
        vfs_subdir: Option<&str>,
    ) -> Self {
        let scripts_dir = scripts_subdir.and_then(|s| resolve_subdir(host, s));
        let vfs_dir = vfs_subdir.and_then(|s| resolve_subdir(host, s));
        let reg = ViseRegistration {
            name: name.to_owned(),
            mod_dir: host.mod_dir().to_owned(),
            shvi_load_fn: load_fn.map_or(0, |f| f as usize),
            shvi_unload_fn: unload_fn.map_or(0, |f| f as usize),
            scripts_dir,
            vfs_dir,
            ..Default::default()
        };
        Self {
            host,
            client: ViseClient::new(host, reg),
        }
    }

    /// A ViceHook plugin: VISE binds its shim's export table, then runs `attach` as its
    /// `DllMain` would run on load (scriptRegister and the rest), then its `ViceHookOnLoad`.
    pub fn build_vicehook(
        host: Host,
        name: &str,
        entries: ViceHookEntries,
        scripts_subdir: Option<&str>,
        vfs_subdir: Option<&str>,
    ) -> Self {
        let scripts_dir = scripts_subdir.and_then(|s| resolve_subdir(host, s));
        let vfs_dir = vfs_subdir.and_then(|s| resolve_subdir(host, s));
        let reg = ViseRegistration {
            name: name.to_owned(),
            mod_dir: host.mod_dir().to_owned(),
            vicehook_bind_fn: entries.bind as usize,
            vicehook_attach_fn: entries.attach as usize,
            vicehook_detach_fn: entries.detach.map_or(0, |f| f as usize),
            vicehook_on_load_fn: entries.on_load.map_or(0, |f| f as usize),
            scripts_dir,
            vfs_dir,
            ..Default::default()
        };
        Self {
            host,
            client: ViseClient::new(host, reg),
        }
    }

    pub fn register_bridge(&self) {
        let reg = self.client.registration();
        self.host.log(
            LogLevel::Info,
            &format!(
                "vise-bridge: registering '{}' (plugin={}, shvi={}, vicehook={}, scripts={:?}, vfs={:?})",
                reg.name,
                reg.init_fn != 0,
                reg.shvi_load_fn != 0,
                reg.vicehook_bind_fn != 0,
                reg.scripts_dir,
                reg.vfs_dir,
            ),
        );
        self.client.attach();
    }

    pub fn shutdown_bridge(&self) {
        self.client.detach();
    }
}

/// Convenience trait to avoid boilerplate in simple VISE bridge mods.
pub trait ViseBridgeSpec: Send + Sync + 'static {
    const NAME: &'static str;
    const SCRIPTS_SUBDIR: Option<&'static str> = Some("scripts");
    const VFS_SUBDIR: Option<&'static str> = None;

    fn init_fn() -> Option<ViseInitFn> {
        None
    }

    fn shutdown_fn() -> Option<ViseShutdownFn> {
        None
    }

    fn shvi_load_fn() -> Option<ShviLoadFn> {
        None
    }

    fn shvi_unload_fn() -> Option<ShviUnloadFn> {
        None
    }
}

pub struct GenericViseMod<S: ViseBridgeSpec> {
    inner: ViseBridgeMod,
    _spec: std::marker::PhantomData<S>,
}

impl<S: ViseBridgeSpec> NativeMod for GenericViseMod<S> {
    fn init(host: Host) -> Result<Self, String> {
        let inner = if S::init_fn().is_some() || S::shvi_load_fn().is_none() {
            ViseBridgeMod::build(
                host,
                S::NAME,
                S::init_fn(),
                S::shutdown_fn(),
                S::SCRIPTS_SUBDIR,
                S::VFS_SUBDIR,
            )
        } else {
            ViseBridgeMod::build_shvi(
                host,
                S::NAME,
                S::shvi_load_fn(),
                S::shvi_unload_fn(),
                S::SCRIPTS_SUBDIR,
                S::VFS_SUBDIR,
            )
        };
        Ok(Self {
            inner,
            _spec: std::marker::PhantomData,
        })
    }

    fn register(&self, _host: Host) -> Result<(), String> {
        self.inner.register_bridge();
        Ok(())
    }

    fn shutdown(&self) {
        self.inner.shutdown_bridge();
    }
}

pub use pengvin_mod;

#[cfg(test)]
mod tests {
    use super::*;
    use pengvin_mod::events::{EventFn, EventsApi};
    use std::collections::BTreeMap;

    #[derive(Default)]
    struct MockBus {
        next_handle: u64,
        subs: BTreeMap<u64, (String, EventFn, usize)>,
        emitted: Vec<(String, String, u32)>,
        subscribe_calls: usize,
        unsubscribe_calls: usize,
    }

    struct MockEvents {
        bus: Box<Mutex<MockBus>>,
    }

    unsafe extern "C" fn mock_subscribe(
        ctx: usize,
        name: Utf8,
        callback: EventFn,
        user: usize,
    ) -> u64 {
        let bus = unsafe { &*(ctx as *const Mutex<MockBus>) };
        let mut bus = bus.lock().unwrap();
        bus.next_handle += 1;
        bus.subscribe_calls += 1;
        let handle = bus.next_handle;
        let topic = unsafe { name.text(4096) }.unwrap().to_owned();
        bus.subs.insert(handle, (topic, callback, user));
        handle
    }

    unsafe extern "C" fn mock_unsubscribe(ctx: usize, handle: u64) -> bool {
        let bus = unsafe { &*(ctx as *const Mutex<MockBus>) };
        let mut bus = bus.lock().unwrap();
        bus.unsubscribe_calls += 1;
        bus.subs.remove(&handle).is_some()
    }

    unsafe extern "C" fn mock_emit(ctx: usize, name: Utf8, payload: Utf8, flags: u32) -> bool {
        let bus = unsafe { &*(ctx as *const Mutex<MockBus>) };
        let mut bus = bus.lock().unwrap();
        let topic = unsafe { name.text(4096) }.unwrap().to_owned();
        let body = unsafe { payload.text(65536) }.unwrap().to_owned();
        bus.emitted.push((topic, body, flags));
        true
    }

    impl MockEvents {
        fn new() -> Self {
            Self {
                bus: Box::new(Mutex::new(MockBus::default())),
            }
        }

        fn events(&self) -> Events {
            Events::new(EventsApi {
                ctx: (&*self.bus as *const Mutex<MockBus>) as usize,
                subscribe: mock_subscribe,
                unsubscribe: mock_unsubscribe,
                emit: mock_emit,
            })
        }

        fn fire_ready(&self) {
            let targets: Vec<(EventFn, usize)> = {
                let bus = self.bus.lock().unwrap();
                bus.subs
                    .values()
                    .filter(|(topic, _, _)| topic == TOPIC_READY)
                    .map(|(_, cb, user)| (*cb, *user))
                    .collect()
            };
            for (cb, user) in targets {
                unsafe { cb(user, Utf8::new(TOPIC_READY), Utf8::new("")) };
            }
        }

        fn emitted(&self) -> Vec<(String, String, u32)> {
            self.bus.lock().unwrap().emitted.clone()
        }

        fn clear_emitted(&self) {
            self.bus.lock().unwrap().emitted.clear();
        }
    }

    #[test]
    fn emits_expected_registration_payloads_for_plugin_scripts_and_vfs() {
        let mock = MockEvents::new();
        let reg = ViseRegistration {
            name: "demo".into(),
            mod_dir: "/mods/demo".into(),
            init_fn: 0x1234,
            shutdown_fn: 0x5678,
            scripts_dir: Some("/mods/demo/scripts".into()),
            vfs_dir: Some("/mods/demo/vfs".into()),
            ..Default::default()
        };
        let client = ViseClient::from_events(mock.events(), reg);
        client.emit_registrations();

        let emitted = mock.emitted();
        assert_eq!(emitted.len(), 3);

        assert_eq!(emitted[0].0, TOPIC_REGISTER_PLUGIN);
        assert_eq!(emitted[0].2, EVENT_EXCLUDE_SELF);
        let plugin_json: serde_json::Value = serde_json::from_str(&emitted[0].1).unwrap();
        assert_eq!(plugin_json["name"], "demo");
        assert_eq!(plugin_json["dir"], "/mods/demo");
        assert_eq!(plugin_json["init"], "0x1234");
        assert_eq!(plugin_json["shutdown"], "0x5678");

        assert_eq!(emitted[1].0, TOPIC_REGISTER_SCRIPTS);
        let scripts_json: serde_json::Value = serde_json::from_str(&emitted[1].1).unwrap();
        assert_eq!(scripts_json["name"], "demo");
        assert_eq!(scripts_json["dir"], "/mods/demo/scripts");

        assert_eq!(emitted[2].0, TOPIC_REGISTER_VFS);
        let vfs_json: serde_json::Value = serde_json::from_str(&emitted[2].1).unwrap();
        assert_eq!(vfs_json["name"], "demo");
        assert_eq!(vfs_json["dir"], "/mods/demo/vfs");
    }

    #[test]
    fn omits_unconfigured_registration_topics() {
        let mock = MockEvents::new();
        let reg = ViseRegistration {
            name: "scripts-only".into(),
            mod_dir: "/mods/scripts-only".into(),
            scripts_dir: Some("/mods/scripts-only/scripts".into()),
            ..Default::default()
        };
        let client = ViseClient::from_events(mock.events(), reg);
        client.emit_registrations();

        let emitted = mock.emitted();
        assert_eq!(emitted.len(), 1);
        assert_eq!(emitted[0].0, TOPIC_REGISTER_SCRIPTS);
    }

    #[test]
    fn attach_survives_move_reemits_on_ready_and_guards_double_attach() {
        let mock = MockEvents::new();
        let reg = ViseRegistration {
            name: "movable".into(),
            mod_dir: "/mods/movable".into(),
            init_fn: 0xbeef,
            ..Default::default()
        };
        let client = ViseClient::from_events(mock.events(), reg);
        client.attach();
        // Calling attach a second time must not leak another subscription handle.
        client.attach();
        assert_eq!(mock.bus.lock().unwrap().subscribe_calls, 1);
        assert_eq!(mock.bus.lock().unwrap().subs.len(), 1);
        assert_eq!(mock.emitted().len(), 2);

        // Move `client` to a new heap location after attach, then trigger `vise:ready`.
        let moved = Box::new(client);
        mock.clear_emitted();
        mock.fire_ready();
        let emitted = mock.emitted();
        assert_eq!(emitted.len(), 1);
        assert_eq!(emitted[0].0, TOPIC_REGISTER_PLUGIN);

        moved.detach();
        assert_eq!(mock.bus.lock().unwrap().subs.len(), 0);
        assert_eq!(mock.bus.lock().unwrap().unsubscribe_calls, 1);

        mock.clear_emitted();
        mock.fire_ready();
        assert!(mock.emitted().is_empty());
    }

    #[test]
    fn drop_unsubscribes_even_without_explicit_detach() {
        let mock = MockEvents::new();
        {
            let reg = ViseRegistration {
                name: "drop-check".into(),
                mod_dir: "/mods/drop-check".into(),
                init_fn: 0x1000,
                ..Default::default()
            };
            let client = ViseClient::from_events(mock.events(), reg);
            client.attach();
            assert_eq!(mock.bus.lock().unwrap().subs.len(), 1);
        }
        // Dropping `client` without calling `detach()` must unsubscribe cleanly.
        assert_eq!(mock.bus.lock().unwrap().subs.len(), 0);
        assert_eq!(mock.bus.lock().unwrap().unsubscribe_calls, 1);

        mock.clear_emitted();
        mock.fire_ready();
        assert!(mock.emitted().is_empty());
    }

    #[test]
    fn emits_shvi_registration_payload_when_configured() {
        let mock = MockEvents::new();
        let reg = ViseRegistration {
            name: "shvi-demo".into(),
            mod_dir: "/mods/shvi-demo".into(),
            shvi_load_fn: 0x2468,
            shvi_unload_fn: 0x1357,
            ..Default::default()
        };
        let client = ViseClient::from_events(mock.events(), reg);
        client.emit_registrations();

        let emitted = mock.emitted();
        assert_eq!(emitted.len(), 1);
        assert_eq!(emitted[0].0, TOPIC_REGISTER_PLUGIN);
        let plugin_json: serde_json::Value = serde_json::from_str(&emitted[0].1).unwrap();
        assert_eq!(plugin_json["name"], "shvi-demo");
        assert_eq!(plugin_json["dir"], "/mods/shvi-demo");
        assert_eq!(plugin_json["shvi_load"], "0x2468");
        assert_eq!(plugin_json["shvi_unload"], "0x1357");
        assert!(plugin_json.get("init").is_none());
    }

    #[test]
    fn emits_vicehook_registration_payload_when_configured() {
        let mock = MockEvents::new();
        let reg = ViseRegistration {
            name: "vh-demo".into(),
            mod_dir: "/mods/vh-demo".into(),
            vicehook_bind_fn: 0x1111,
            vicehook_attach_fn: 0x2222,
            vicehook_detach_fn: 0x3333,
            ..Default::default()
        };
        let client = ViseClient::from_events(mock.events(), reg);
        client.emit_registrations();

        let emitted = mock.emitted();
        assert_eq!(emitted.len(), 1);
        assert_eq!(emitted[0].0, TOPIC_REGISTER_PLUGIN);
        let plugin_json: serde_json::Value = serde_json::from_str(&emitted[0].1).unwrap();
        assert_eq!(plugin_json["name"], "vh-demo");
        assert_eq!(plugin_json["dir"], "/mods/vh-demo");
        assert_eq!(plugin_json["vicehook_bind"], "0x1111");
        assert_eq!(plugin_json["vicehook_attach"], "0x2222");
        assert_eq!(plugin_json["vicehook_detach"], "0x3333");
        assert_eq!(plugin_json["vicehook_on_load"], "0x0");
        assert!(plugin_json.get("init").is_none());
        assert!(plugin_json.get("shvi_load").is_none());
    }

    #[test]
    fn omits_vicehook_registration_without_attach_entry() {
        let mock = MockEvents::new();
        let reg = ViseRegistration {
            name: "vh-no-attach".into(),
            mod_dir: "/mods/vh-no-attach".into(),
            vicehook_bind_fn: 0x1111,
            ..Default::default()
        };
        let client = ViseClient::from_events(mock.events(), reg);
        client.emit_registrations();
        assert!(mock.emitted().is_empty());
    }

    #[test]
    fn resolve_subdir_finds_existing_directory_only() {
        let tmp = std::env::temp_dir().join(format!("vise-bridge-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(tmp.join("scripts")).unwrap();

        assert_eq!(
            resolve_subdir_in(tmp.to_str().unwrap(), "scripts").as_deref(),
            Some(tmp.join("scripts").to_str().unwrap())
        );
        assert_eq!(resolve_subdir_in(tmp.to_str().unwrap(), "missing"), None);
        assert_eq!(resolve_subdir_in("", "scripts"), None);

        let _ = std::fs::remove_dir_all(&tmp);
    }
}
